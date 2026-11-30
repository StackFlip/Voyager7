//! Bounded staging model for the native Settings window.
extern crate alloc;
use crate::{
    bindings::Bindings, colors::Colors, config::Config, font_config::FontConfig,
    interaction::Interaction,
};
use alloc::{format, string::String, vec::Vec};
#[derive(Debug, Clone)]
pub struct Row {
    pub key: String,
    pub value: String,
    pub source: String,
    pub documentation: String,
    pub staged: Option<Option<String>>,
}
impl Row {
    /// Stage a value only when its normalized meaning differs from the snapshot.
    pub fn stage(&mut self, value: String) {
        self.staged = if normalized(&self.key, &value) == normalized(&self.key, &self.value) {
            None
        } else {
            Some(Some(value))
        };
    }
}
fn normalized(key: &str, value: &str) -> String {
    if !flags(key).is_empty() && !value.contains('\n') {
        return flag_value(key, &flag_states(key, value.trim()));
    }
    if repeatable(key) {
        return value
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                if key == "palette" {
                    s.split_once('=').map_or_else(
                        || String::from(s),
                        |(n, c)| format!("{}={}", n.trim(), normalized("background", c)),
                    )
                } else {
                    String::from(s)
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    let value = if key == "selection-word-chars" {
        value
    } else {
        value.trim()
    };
    if crate::colors::KEYS.contains(&key)
        && let Some(rgb) = crate::colors::rgb(value)
    {
        return format!("{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
    }
    if choices(key) == ["true", "false"] {
        return String::from(match value {
            "1" | "t" | "T" => "true",
            "0" | "f" | "F" => "false",
            _ => value,
        });
    }
    String::from(value)
}
#[derive(Debug)]
pub struct Editor {
    pub rows: Vec<Row>,
    pub original: Option<Vec<u8>>,
    /// What Apply starts from when there is no file yet: the configuration
    /// template (`config_template`), so a file Settings creates explains
    /// itself like one created at start-up.
    pub template: Option<String>,
    /// The fonts an empty `font-family` uses, in order (the platform fills
    /// it from the fonts it finds).
    pub default_fonts: Vec<String>,
}
#[must_use]
pub fn choices(key: &str) -> &'static [&'static str] {
    match key {
        "shell-integration" => &[
            "detect",
            "none",
            "cmd",
            "powershell",
            "pwsh",
            "bash",
            "elvish",
            "fish",
            "nushell",
            "zsh",
        ],
        "window-theme" => &["auto", "system", "light", "dark", "ghostty"],
        "v7-bidi" => &["implicit", "off"],
        "v7-bidi-base" => &["auto", "ltr", "rtl"],
        "window-show-tab-bar" => &["auto", "always", "never"],
        "v7-conpty" => &["auto", "bundled", "system", "scraper"],
        "v7-nostalgia-font" => &["anakron", "terminal"],
        "mouse-shift-capture" => &["false", "true", "always", "never"],
        "copy-on-select" => &["none", "clipboard", "primary", "both", "true", "false"],
        "clipboard-read" | "clipboard-write" => &["allow", "deny", "ask"],
        "right-click-action" => &["copy-or-paste", "copy", "paste", "ignore", "context-menu"],
        "resize-overlay" => &["after-first", "always", "never"],
        "notify-on-command-finish" => &["never", "unfocused", "always"],
        "resize-overlay-position" => &[
            "center",
            "top-left",
            "top-center",
            "top-right",
            "bottom-left",
            "bottom-center",
            "bottom-right",
        ],
        "tab-inherit-working-directory"
        | "window-inherit-working-directory"
        | "window-inherit-font-size"
        | "split-inherit-working-directory"
        | "focus-follows-mouse"
        | "quit-after-last-window-closed"
        | "window-step-resize"
        | "background-opacity-cells"
        | "v7-window-save-scrollback"
        | "v7-tab-animations"
        | "v7-legacy-default-colors"
        | "v7-win7-vt"
        | "v7-nostalgia"
        | "v7-taskbar-progress"
        | "v7-title-progress"
        | "v7-taskbar-tabs"
        | "v7-profiles"
        | "v7-profile-detect"
        | "v7-profile-fragments"
        | "v7-profile-elevate"
        | "v7-profile-hidden"
        | "progress-style"
        | "selection-clear-on-typing"
        | "selection-clear-on-copy"
        | "mouse-reporting"
        | "link-url"
        | "link-osc8"
        | "clipboard-trim-trailing-spaces"
        | "clipboard-paste-protection"
        | "clipboard-paste-bracketed-safe"
        | "v7-clipboard-paste-trim"
        | "title-report"
        | "vt-xt-checksum-report"
        | "mouse-hide-while-typing" => &["true", "false"],
        _ => surface_choices(key),
    }
}
/// Choices of the cursor and link keys, then the window keys'.
fn surface_choices(key: &str) -> &'static [&'static str] {
    match key {
        "cursor-style" => &["block", "bar", "underline", "block_hollow"],
        "cursor-style-blink" => &["", "true", "false"],
        "link-previews" => &["true", "false", "osc8"],
        crate::drop_paths::KEY => &crate::drop_paths::VALUES,
        _ => crate::window_config::choices(key),
    }
}
#[must_use]
pub fn repeatable(key: &str) -> bool {
    [
        "palette",
        "keybind",
        "font-family",
        "font-feature",
        "font-variation",
        "font-variation-bold",
        "font-variation-italic",
        "font-variation-bold-italic",
        "v7-profile-order",
        crate::env::KEY,
    ]
    .contains(&key)
}
/// The drop-down entries Settings offers for `key`: (value, label). Most
/// keys offer every valid value as is; `window-theme` offers four, labelled,
/// while every Ghostty value still parses.
#[must_use]
pub fn options(key: &str) -> Vec<(&'static str, &'static str)> {
    if key == crate::window_theme::KEY {
        return crate::window_theme::CHOICES.to_vec();
    }
    if key == "cursor-style-blink" {
        return alloc::vec![
            ("", "default (blinks)"),
            ("true", "true"),
            ("false", "false")
        ];
    }
    choices(key).iter().map(|value| (*value, *value)).collect()
}
/// The entry of `options(key)` that shows `value`: `window-theme`'s empty
/// value and `ghostty` show as Automatic (`auto`), which they act as.
#[must_use]
pub fn selected(key: &str, value: &str) -> Option<usize> {
    let value = match (key, value) {
        (crate::window_theme::KEY, "" | "ghostty") => "auto",
        _ => value,
    };
    options(key).iter().position(|(option, _)| *option == value)
}
/// The typed editor Settings shows for a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A one-line text field.
    Text,
    /// A colour: swatch, hex field and the system colour picker.
    Color,
    /// A drop-down of `options`.
    Choice,
    /// A check box: `true` or `false`.
    Toggle,
    /// A number field with a spin button (`Number`).
    Number(Number),
    /// A Ghostty duration field with a spin button.
    Duration,
    /// A repeatable key: an ordered list of entries.
    List,
    /// `font-family`: the list plus a picker of installed fonts.
    Fonts,
    /// Ghostty's packed flags (`flags`): a check box per flag.
    Flags,
    /// `keybind`: shortcuts and actions (`keybind_editor`).
    Keybind,
    /// `theme`: the theme picker (`theme_picker`).
    Theme,
    /// `palette`: the 256 colours as a grid of swatches.
    Palette,
}
/// The flags of a key in Ghostty's packed-struct syntax (`true`, `false`,
/// or a comma list of names, each optionally prefixed with `no-`, over the
/// defaults), with their defaults; empty for other keys.
#[must_use]
pub fn flags(key: &str) -> &'static [(&'static str, bool)] {
    match key {
        "app-notifications" => &[("clipboard-copy", true), ("config-reload", true)],
        "bell-features" => &[
            ("system", false),
            ("audio", false),
            ("attention", true),
            ("title", true),
            ("border", false),
        ],
        "notify-on-command-finish-action" => &[("bell", true), ("notify", false)],
        "split-preserve-zoom" => &[("navigation", false)],
        "scroll-to-bottom" => &[("keystroke", true), ("output", false)],
        "vt-xt-checksum-extension" => &[
            ("negate", true),
            ("attributes", true),
            ("trim", true),
            ("undrawn", false),
            ("full", false),
        ],
        // Ghostty's features; Voyager7 acts on `title` (README).
        "shell-integration-features" => &[
            ("cursor", true),
            ("sudo", false),
            ("title", true),
            ("ssh-env", false),
            ("ssh-terminfo", false),
            ("path", true),
        ],
        _ => &[],
    }
}
/// Each flag of `key` as `value` sets it over the defaults; names the key
/// does not have are ignored.
#[must_use]
pub fn flag_states(key: &str, value: &str) -> Vec<bool> {
    let table = flags(key);
    let all = match value {
        "1" | "t" | "T" | "true" => Some(true),
        "0" | "f" | "F" | "false" => Some(false),
        _ => None,
    };
    let mut states: Vec<bool> = table.iter().map(|(_, on)| all.unwrap_or(*on)).collect();
    if all.is_none() {
        for part in value.split(',').map(|p| p.trim_matches([' ', '\t'])) {
            let (name, on) = part
                .strip_prefix("no-")
                .map_or((part, true), |n| (n, false));
            if let Some(index) = table.iter().position(|(n, _)| *n == name)
                && let Some(slot) = states.get_mut(index)
            {
                *slot = on;
            }
        }
    }
    states
}
/// The value for `states` of `key`'s flags: every flag, as `+show-config`
/// writes it (`clipboard-copy,no-config-reload`).
#[must_use]
pub fn flag_value(key: &str, states: &[bool]) -> String {
    flags(key)
        .iter()
        .zip(states)
        .map(|((name, _), on)| {
            if *on {
                String::from(*name)
            } else {
                format!("no-{name}")
            }
        })
        .collect::<Vec<_>>()
        .join(",")
}
/// Bounds and step of a number, in units of `10^-decimals`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Number {
    pub min: i64,
    pub max: i64,
    pub step: i64,
    pub decimals: u32,
}
/// The editor for `key`.
#[must_use]
pub fn kind(key: &str) -> Kind {
    let number = |min, max, step, decimals| {
        Kind::Number(Number {
            min,
            max,
            step,
            decimals,
        })
    };
    if !flags(key).is_empty() {
        return Kind::Flags;
    }
    match key {
        "font-family" => Kind::Fonts,
        "keybind" => Kind::Keybind,
        crate::themes::KEY => Kind::Theme,
        "palette" => Kind::Palette,
        // Ghostty's font-size is points, fractions allowed; 1 point steps.
        "font-size" => number(10, 2550, 10, 1),
        // Clamped by Ghostty to 0.15..1.
        "unfocused-split-opacity" => number(15, 100, 5, 2),
        // Both clamped by Ghostty to 0..1.
        "bell-audio-volume" | "background-opacity" => number(0, 100, 5, 2),
        // Cells; 0 leaves the size to Windows.
        "window-width" | "window-height" => number(0, 1000, 1, 0),
        // Bytes; `unlimited` is still typed. One MiB a step.
        "clipboard-write-limit-bytes" => number(0, 4_294_967_295, 1_048_576, 0),
        "notify-on-command-finish-after" | "resize-overlay-duration" | "undo-timeout" => {
            Kind::Duration
        }
        key if repeatable(key) => Kind::List,
        key if crate::colors::KEYS.contains(&key) => Kind::Color,
        "split-divider-color" | "unfocused-split-fill" | "v7-profile-tab-color" => Kind::Color,
        key if choices(key) == ["true", "false"] => Kind::Toggle,
        key if !choices(key).is_empty() => Kind::Choice,
        _ => Kind::Text,
    }
}
/// The value one spin step (`delta` steps, negative is down) from `value`
/// for a number or duration key; None for other keys. A value that does not
/// parse starts from the lower bound (numbers) or zero (durations).
#[must_use]
pub fn step(key: &str, value: &str, delta: i32) -> Option<String> {
    match kind(key) {
        Kind::Number(number) => {
            let scale = 10_i64.pow(number.decimals);
            let current = decimal(value.trim(), number.decimals).unwrap_or(number.min);
            // Snap to the step grid, then move.
            let snapped = current - current.rem_euclid(number.step);
            let moved = if delta < 0 && snapped != current {
                snapped + i64::from(delta + 1) * number.step
            } else {
                snapped + i64::from(delta) * number.step
            };
            let next = moved.clamp(number.min, number.max);
            let whole = next / scale;
            let fraction = next % scale;
            if fraction == 0 {
                return Some(format!("{whole}"));
            }
            let width = usize::try_from(number.decimals).unwrap_or(0);
            let digits = format!("{fraction:0width$}");
            Some(format!("{whole}.{}", digits.trim_end_matches('0')))
        }
        Kind::Duration => {
            let ms = crate::resize_overlay::duration_ms(value.trim()).unwrap_or(0);
            // Whole seconds from one second up, 50 ms below it.
            let unit: u64 = if ms > 1000 || (ms == 1000 && delta > 0) {
                1000
            } else {
                50
            };
            let snapped = ms - ms % unit;
            let magnitude = u64::from(delta.unsigned_abs()) * unit;
            let next = if delta < 0 {
                let base = if snapped == ms { ms } else { snapped + unit };
                base.saturating_sub(magnitude)
            } else {
                snapped.saturating_add(magnitude)
            };
            // Empty would reset the key; zero is written as a bare 0.
            Some(if next == 0 {
                String::from("0")
            } else {
                crate::command_finish::duration(next.min(86_400_000))
            })
        }
        _ => None,
    }
}
/// A decimal string as a whole number of `10^-decimals` units, rounded.
fn decimal(text: &str, decimals: u32) -> Option<i64> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if !whole.bytes().all(|b| b.is_ascii_digit()) || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut value: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let mut digits = fraction.bytes();
    for _ in 0..decimals {
        value = value.checked_mul(10)?;
        value += i64::from(digits.next().map_or(0, |d| d - b'0'));
    }
    if digits.next().is_some_and(|d| d >= b'5') {
        value += 1;
    }
    Some(value)
}
/// What a valid value looks like, phrased to follow "Expected".
#[must_use]
pub fn expected(key: &str) -> String {
    let options = choices(key);
    if !options.is_empty() {
        return format!("one of: {}", options.join(", "));
    }
    String::from(match key {
        "palette" => "N=COLOR, where N is a palette index from 0 to 255",
        "font-size" => "a size in points, such as 12",
        "font-family" => "an installed font family name",
        "font-feature" => "an OpenType feature such as calt, -liga or ss01=2",
        "font-variation"
        | "font-variation-bold"
        | "font-variation-italic"
        | "font-variation-bold-italic" => "an axis and value such as wght=600, one per line",
        "font-style" | "font-style-bold" | "font-style-italic" | "font-style-bold-italic" => {
            "default, false, or a style name such as Medium"
        }
        "keybind" => "trigger=action, such as ctrl+shift+c=copy_to_clipboard",
        "mouse-scroll-multiplier" => "a number, or discrete:N,precision:N",
        "clipboard-write-limit-bytes" => "a number of bytes",
        "scrollback-limit" | "scrollback-limit-bytes" => "a number of bytes, or unlimited",
        "scrollback-limit-lines" => "a number of lines, or unlimited",
        "env" => "NAME=VALUE, one per line; NAME= removes it",
        "term" => "a terminal name such as xterm-256color, or empty to leave TERM alone",
        "click-repeat-interval" => "milliseconds; 0 uses Windows' double-click time",
        "selection-word-chars" => "the characters that end a word",
        "app-notifications" => {
            "true, false, or a comma list of clipboard-copy and config-reload, each optionally prefixed with no-"
        }
        "notify-on-command-finish-action" => {
            "true, false, or a comma list of bell and notify, each optionally prefixed with no-"
        }
        "bell-features" => {
            "true, false, or a comma list of system, audio, attention, title and border, each optionally prefixed with no-"
        }
        "notify-on-command-finish-after" | "undo-timeout" => "a duration such as 5s or 1m30s",
        "window-padding-x" | "window-padding-y" => "points, such as 2, or two values such as 2,4",
        "window-width" | "window-height" => "a number of cells, or 0",
        "window-position-x" | "window-position-y" => "pixels from -32768 to 32767",
        "background-opacity" | "cursor-opacity" => "a number from 0 to 1",
        "background-blur" => "true, false, or an intensity from 0 to 255",
        "v7-default-profile" => "a profile name",
        "command" | "initial-command" => "a command line",
        "v7-profile-order" => "profile names, one per line",
        "v7-profile-name" => "the name shown for this profile",
        "v7-profile-icon" => "an .ico, .exe or .dll path with an optional ,INDEX",
        "v7-profile-tab-color" => "a color such as #2d6cdf",
        key if crate::colors::KEYS.contains(&key) => "a color such as #RRGGBB or an X11 color name",
        _ => "a supported value",
    })
}
/// One-line diagnostic for a rejected value: `key: invalid value "v". Expected ….`
#[must_use]
pub fn invalid(key: &str, value: &str) -> String {
    let mut shown: String = value.chars().take(64).collect();
    if shown.len() < value.len() {
        shown.push('…');
    }
    format!(
        "{key}: invalid value \"{shown}\". Expected {}.",
        expected(key)
    )
}
/// Short source label for list display; the full path remains in `Row::source`.
#[must_use]
pub fn source_label(source: &str) -> String {
    let mut label = String::new();
    for part in source.split("; ") {
        let name = match part {
            "default" => "Default",
            "CLI override" => "Command line",
            path => path.rsplit(['\\', '/']).next().unwrap_or(path),
        };
        if !label.is_empty() {
            label.push_str(", ");
        }
        label.push_str(name);
    }
    label
}
#[must_use]
pub fn valid(key: &str, text: &str) -> bool {
    if text.len() > crate::config::FILE_BYTES_MAX || text.contains('\0') {
        return false;
    }
    let mut colors = Colors::default();
    let mut font = FontConfig::default();
    let mut bindings = Bindings::default();
    let mut interaction = Interaction::default();
    let values: Vec<_> = if repeatable(key) {
        text.lines().collect()
    } else {
        alloc::vec![text]
    };
    values.iter().all(|value| {
        if value.contains(['\r', '\n']) {
            return false;
        }
        if key.starts_with("shell-integration") {
            crate::shell_integration::Integration::default().set(key, value)
        } else if crate::colors::KEYS.contains(&key) {
            colors.set(key, value)
        } else if crate::font_config::KEYS.contains(&key) {
            font.set(key, value)
        } else if crate::interaction::KEYS.contains(&key) {
            interaction.set(key, value)
        } else if crate::notifications::KEYS.contains(&key) {
            crate::notifications::Notifications::default().set(key, value)
        } else if crate::splits::KEYS.contains(&key) {
            crate::splits::Splits::default().set(key, value)
        } else if crate::command_finish::KEYS.contains(&key) {
            crate::command_finish::CommandFinish::default().set(key, value)
        } else if crate::window_config::KEYS.contains(&key) {
            crate::window_config::WindowConfig::default().set(key, value)
        } else if key == "class" {
            value.len() <= 96 && !value.contains('\0')
        } else if key == "keybind" {
            bindings.set(value)
        } else if key == crate::themes::KEY {
            crate::themes::Theme::parse(value).is_ok()
        } else if crate::profiles::KEYS.contains(&key) {
            crate::profiles::ProfileConfig::default().set(key, value)
        } else if crate::scrollback::KEYS.contains(&key) {
            crate::scrollback::Scrollback::default().set(key, value)
        } else if crate::cursor_config::KEYS.contains(&key) {
            crate::cursor_config::CursorConfig::default().set(key, value)
        } else if key == crate::env::KEY {
            crate::env::Env::default().set(value)
        } else if crate::terminal_options::KEYS.contains(&key) {
            crate::terminal_options::TerminalOptions::default().set(key, value)
        } else {
            value.is_empty() || choices(key).contains(value)
        }
    })
}
impl Editor {
    pub fn new(
        config: &Config,
        defaults: Vec<(String, String)>,
        original: Option<Vec<u8>>,
    ) -> Self {
        let mut rows: Vec<Row> = Vec::new();
        for (key, value) in defaults {
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .map_or_else(|| value.clone(), String::from);
            if let Some(row) = rows.iter_mut().find(|r| r.key == key) {
                row.value.push('\n');
                row.value.push_str(&value);
            } else {
                rows.push(Row {
                    key,
                    value,
                    source: "default".into(),
                    documentation: String::new(),
                    staged: None,
                });
            }
        }
        for row in &mut rows {
            let default = row.value.clone();
            let mut seen = false;
            for (i, (key, value)) in config
                .entries
                .iter()
                .enumerate()
                .filter(|(_, (k, _))| k == &row.key)
            {
                if repeatable(key) && seen && !value.is_empty() {
                    row.value.push('\n');
                    row.value.push_str(value);
                } else {
                    row.value = if value.is_empty() {
                        default.clone()
                    } else {
                        value.clone()
                    };
                }
                seen = true;
                let source = config.sources.get(i).map_or("", String::as_str);
                let source = if source.is_empty() {
                    "CLI override"
                } else {
                    source
                };
                if !repeatable(key) {
                    row.source = source.into();
                } else if !row.source.contains(source) {
                    row.source = if row.source == "default" {
                        source.into()
                    } else {
                        format!("{}; {source}", row.source)
                    };
                }
            }
        }
        booleans(&mut rows);
        effective_lists(config, &mut rows);
        crate::sort::by(&mut rows, |a, b| a.key.cmp(&b.key));
        Self {
            rows,
            original,
            template: None,
            default_fonts: Vec::new(),
        }
    }
    #[must_use]
    pub fn dirty(&self) -> bool {
        self.rows.iter().any(|r| r.staged.is_some())
    }
    #[must_use]
    pub fn changed(&self, current: Option<&[u8]>) -> bool {
        self.original.as_deref() != current
    }
    /// # Errors
    /// Returns invalid staged values, UTF-8 or output exceeding the config limit.
    pub fn render(&self) -> Result<String, String> {
        let mut text: String = match (&self.original, &self.template) {
            (None, Some(template)) => template.clone(),
            (original, _) => core::str::from_utf8(original.as_deref().unwrap_or_default())
                .map_err(|_| String::from("Invalid UTF-8"))?
                .into(),
        };
        for row in &self.rows {
            let Some(value) = &row.staged else {
                continue;
            };
            if let Some(value) = value
                && !valid(&row.key, value)
            {
                let first = if repeatable(&row.key) {
                    value.lines().find(|line| !valid(&row.key, line))
                } else {
                    None
                };
                return Err(invalid(&row.key, first.unwrap_or(value)));
            }
            text = edit_row(&text, &row.key, value.as_deref()).ok_or("Config edit failed")?;
        }
        if text.len() > crate::config::FILE_BYTES_MAX {
            return Err("Config exceeds 1 MiB".into());
        }
        Ok(text)
    }
}

/// Ghostty's boolean spellings shown as `true` and `false`.
fn booleans(rows: &mut [Row]) {
    for row in rows {
        if choices(&row.key) == ["true", "false"] {
            row.value = match row.value.as_str() {
                "1" | "t" | "T" => String::from("true"),
                "0" | "f" | "F" => String::from("false"),
                _ => row.value.clone(),
            };
        }
    }
}
fn effective_lists(config: &Config, rows: &mut [Row]) {
    let mut colors = Colors::default();
    // The keybind lines since the last reset (an empty value).
    let mut keybinds: Vec<&str> = Vec::new();
    for (k, v) in &config.entries {
        if crate::colors::KEYS.contains(&k.as_str()) {
            colors.set(k, v);
        }
        if k == "keybind" {
            if v.is_empty() {
                keybinds.clear();
            } else {
                keybinds.push(v);
            }
        }
    }
    for row in rows {
        // `palette` keeps the lines as written: Settings writes back only
        // the colours set, so a theme's other colours still show.
        if crate::colors::KEYS.contains(&row.key.as_str()) && row.key != "palette" {
            row.value = colors
                .entries()
                .into_iter()
                .filter(|(k, _)| k == &row.key)
                .map(|(_, v)| v)
                .collect::<Vec<_>>()
                .join("\n");
        }
        if row.key == "keybind" {
            // What differs from the defaults (`keybind_editor`).
            let effective = crate::keybind_editor::effective(&keybinds.join("\n"));
            row.value = crate::keybind_editor::value(&effective);
        }
    }
}

/// Defaults of the keys a profile can also set (ADR 0013), and scrollback.
const SURFACE_DEFAULTS: [(&str, &str); 21] = [
    ("title-report", "false"),
    ("vt-xt-checksum-report", "false"),
    (
        "vt-xt-checksum-extension",
        "negate,attributes,trim,no-undrawn,no-full",
    ),
    ("cursor-opacity", "1"),
    ("term", ""),
    ("click-repeat-interval", "0"),
    ("scroll-to-bottom", "keystroke,no-output"),
    ("mouse-hide-while-typing", "false"),
    ("font-variation", ""),
    ("font-variation-bold", ""),
    ("font-variation-italic", ""),
    ("font-variation-bold-italic", ""),
    ("font-style", "default"),
    ("font-style-bold", "default"),
    ("font-style-italic", "default"),
    ("font-style-bold-italic", "default"),
    ("scrollback-limit-bytes", "50000000"),
    ("scrollback-limit-lines", "unlimited"),
    ("cursor-style", "block"),
    ("cursor-style-blink", ""),
    (crate::env::KEY, ""),
];
/// What `+show-config --changes-only` (its default) prints of `entries`:
/// those not at their default. As in Ghostty, `palette` is one value: its
/// 256 lines all show when any colour differs from the default palette,
/// and none show otherwise.
#[must_use]
pub fn changed_entries(entries: Vec<(String, String)>) -> Vec<(String, String)> {
    let defaults = defaults_entries();
    let palette = |e: &(String, String)| e.0 == "palette";
    let default_palette: Vec<_> = crate::colors::Colors::default()
        .entries()
        .into_iter()
        .filter(palette)
        .collect();
    let palette_changed = !entries.iter().filter(|e| palette(e)).eq(&default_palette);
    entries
        .into_iter()
        .filter(|e| {
            if palette(e) {
                palette_changed
            } else {
                !defaults.contains(e)
            }
        })
        .collect()
}
#[must_use]
pub fn defaults_entries() -> Vec<(String, String)> {
    // Only settings Voyager7 implements are effective defaults (ADR 0010).
    let interaction = crate::interaction::Interaction::default();
    let text = format!(
        "v7-bidi=implicit\nv7-bidi-base=auto\nv7-conpty=auto\nv7-legacy-default-colors=true\nv7-win7-vt=true\nv7-nostalgia=false\nv7-nostalgia-font=anakron\nv7-tab-animations=true\nv7-taskbar-progress=true\nv7-title-progress=true\nv7-taskbar-tabs=true\napp-notifications=clipboard-copy,config-reload\nprogress-style=true\nselection-clear-on-typing={}\nselection-clear-on-copy={}\nselection-word-chars=\"\\t '\\\"│`|:;,()[]{{}}<>$\"\nmouse-reporting={}\nmouse-shift-capture={}\nmouse-scroll-multiplier=discrete:{},precision:{}\ncopy-on-select=none\nclipboard-trim-trailing-spaces={}\nclipboard-paste-protection={}\nclipboard-paste-bracketed-safe={}\nv7-clipboard-paste-trim={}\nright-click-action={}\nclipboard-read={}\nclipboard-write={}\nclipboard-write-limit-bytes={}\nlink-url=true\nlink-osc8=true\nlink-previews=true\n",
        interaction.clear_typing,
        interaction.clear_copy,
        interaction.reporting,
        interaction.shift_capture,
        interaction.discrete,
        interaction.precision,
        interaction.trim,
        interaction.paste_protection,
        interaction.bracketed_safe,
        interaction.paste_trim,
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
    // The palette's default is the theme's or Ghostty's: no lines.
    entries.extend(
        crate::colors::Colors::default()
            .entries()
            .into_iter()
            .filter(|(key, _)| key != "palette"),
    );
    entries.push(("palette".into(), String::new()));
    entries.extend(crate::splits::Splits::default().entries());
    entries.extend(crate::command_finish::CommandFinish::default().entries());
    entries.extend(crate::window_config::WindowConfig::default().entries());
    for (k, v) in [
        ("shell-integration", "detect"),
        ("shell-integration-features", "title"),
        ("tab-inherit-working-directory", "true"),
        ("window-inherit-working-directory", "true"),
        ("window-inherit-font-size", "true"),
        ("class", "Voyager7"),
        ("window-theme", "auto"),
        ("theme", ""),
        ("quit-after-last-window-closed", "true"),
        ("window-show-tab-bar", "always"),
        ("font-family", ""),
        ("font-size", "12"),
        ("font-feature", ""),
        ("keybind", ""),
        ("command", ""),
        ("initial-command", ""),
        // ADR 0015: programs the default-terminal hook leaves alone.
        ("v7-default-terminal-exclude", ""),
        (
            "v7-profiles",
            if crate::profiles::ENABLED_DEFAULT {
                "true"
            } else {
                "false"
            },
        ),
        ("v7-profile-detect", "true"),
        ("v7-profile-fragments", "true"),
        ("v7-default-profile", ""),
        ("v7-profile-order", ""),
    ] {
        entries.push((k.into(), v.into()));
    }
    for (k, v) in SURFACE_DEFAULTS {
        entries.push((k.into(), v.into()));
    }
    entries
}

// The editor holds parser values, so protect whitespace and literal outer
// quotes from the file parser's trimming and one-pair quote removal.
fn serialized(value: &str) -> String {
    if value.trim() != value || (value.starts_with('"') && value.ends_with('"')) {
        format!("\"{value}\"")
    } else {
        value.into()
    }
}
fn edit_row(text: &str, key: &str, value: Option<&str>) -> Option<String> {
    if repeatable(key)
        && let Some(value) = value
    {
        let values = value.lines().map(serialized).collect::<Vec<_>>();
        crate::config_edit::edit_list(
            text,
            key,
            &values.iter().map(String::as_str).collect::<Vec<_>>(),
        )
    } else {
        crate::config_edit::edit(text, key, value.map(serialized).as_deref())
    }
}

#[cfg(test)]
mod normalization_tests {
    use super::*;
    #[test]
    fn reverted_values_are_clean() {
        for (key, before, after) in [
            ("background", "#aabbcc", "AABBCC"),
            ("mouse-reporting", "true", "T"),
            (
                "font-family",
                "Consolas\nCourier New",
                " Consolas\r\nCourier New\n",
            ),
            ("palette", "1=#abcdef", "1 = ABCDEF"),
        ] {
            let mut row = Row {
                key: key.into(),
                value: before.into(),
                source: String::new(),
                documentation: String::new(),
                staged: None,
            };
            row.stage("changed".into());
            assert!(row.staged.is_some());
            row.stage(after.into());
            assert!(row.staged.is_none(), "{key}");
        }
        assert_ne!(
            normalized("font-family", "A\nB"),
            normalized("font-family", "B\nA")
        );
    }
}
