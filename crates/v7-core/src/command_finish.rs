//! Ghostty's command-finish notifications and bell, with the pinned
//! Ghostty's names, values and defaults (`Config.zig`):
//! `notify-on-command-finish`, `notify-on-command-finish-action`,
//! `notify-on-command-finish-after`, `bell-features`, `bell-audio-path` and
//! `bell-audio-volume`.
//!
//! A shell marks each command with OSC 133 (`C` when it starts, `D` with its
//! exit code when it ends). [`Timer`] measures it the way Ghostty's
//! `Surface.zig` does, [`CommandFinish::actions`] decides as GTK's
//! `Surface.commandFinished` does, and [`Finished`] holds the notification's
//! text.
extern crate alloc;
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;

/// Every key this module implements.
pub const KEYS: [&str; 6] = [
    "notify-on-command-finish",
    "notify-on-command-finish-action",
    "notify-on-command-finish-after",
    "bell-features",
    "bell-audio-path",
    "bell-audio-volume",
];

/// `notify-on-command-finish`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Never,
    /// Only when the command's surface does not have the keyboard focus.
    Unfocused,
    Always,
}
impl When {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Unfocused => "unfocused",
            Self::Always => "always",
        }
    }
}

/// `notify-on-command-finish-action`: ring the bell, send a desktop
/// notification, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub bell: bool,
    pub notify: bool,
}
impl Actions {
    const DEFAULT: Self = Self {
        bell: true,
        notify: false,
    };
}

/// `bell-features`. Ghostty's defaults: `attention` and `title`.
#[allow(clippy::struct_excessive_bools)] // Independent user switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bell {
    /// The system's alert sound.
    pub system: bool,
    /// Play `bell-audio-path` at `bell-audio-volume`.
    pub audio: bool,
    /// Flash the taskbar button while the window is not active.
    pub attention: bool,
    /// "🔔 " before the tab title until the terminal has the focus.
    pub title: bool,
    /// A border around the terminal; accepted, not drawn.
    pub border: bool,
}
impl Bell {
    const DEFAULT: Self = Self {
        system: false,
        audio: false,
        attention: true,
        title: true,
        border: false,
    };
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommandFinish {
    pub when: When,
    pub action: Actions,
    /// `notify-on-command-finish-after`, in milliseconds.
    pub after_ms: u64,
    pub bell: Bell,
    /// `bell-audio-path`, as the settings loader resolved it
    /// (`Config::path_value`); a leading `?` marks it optional.
    pub audio_path: Option<String>,
    /// `bell-audio-volume`, kept as given; [`Self::volume_per_mille`]
    /// clamps it to 0..1 as Ghostty does when it plays.
    pub audio_volume: f64,
}
/// Ghostty's default `notify-on-command-finish-after`: five seconds.
const AFTER_MS: u64 = 5_000;
/// Ghostty's default `bell-audio-volume`.
const AUDIO_VOLUME: f64 = 0.5;
impl Default for CommandFinish {
    fn default() -> Self {
        Self {
            when: When::Never,
            action: Actions::DEFAULT,
            after_ms: AFTER_MS,
            bell: Bell::DEFAULT,
            audio_path: None,
            audio_volume: AUDIO_VOLUME,
        }
    }
}

/// Ghostty's `parseBool`.
fn boolean(value: &str) -> Option<bool> {
    match value {
        "1" | "t" | "T" | "true" => Some(true),
        "0" | "f" | "F" | "false" => Some(false),
        _ => None,
    }
}

/// Ghostty's `parsePackedStruct`: `true`/`false` set every field; otherwise
/// a comma list of field names, each optionally prefixed with `no-`, applied
/// over the defaults. An empty value restores the defaults.
fn packed<const N: usize>(value: &str, defaults: [bool; N], names: [&str; N]) -> Option<[bool; N]> {
    if let Some(all) = boolean(value) {
        return Some([all; N]);
    }
    let mut fields = defaults;
    if value.is_empty() {
        return Some(fields);
    }
    for part in value.split(',') {
        let part = part.trim_matches([' ', '\t']);
        let (name, enabled) = part
            .strip_prefix("no-")
            .map_or((part, true), |name| (name, false));
        let index = names.iter().position(|n| *n == name)?;
        *fields.get_mut(index)? = enabled;
    }
    Some(fields)
}

impl CommandFinish {
    /// Apply one key; false for an unknown key or an invalid value, which
    /// keeps the previous value. An empty value restores the default.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        match key {
            "notify-on-command-finish" => {
                self.when = match value {
                    "" | "never" => When::Never,
                    "unfocused" => When::Unfocused,
                    "always" => When::Always,
                    _ => return false,
                };
            }
            "notify-on-command-finish-action" => {
                let d = Actions::DEFAULT;
                let Some([bell, notify]) = packed(value, [d.bell, d.notify], ["bell", "notify"])
                else {
                    return false;
                };
                self.action = Actions { bell, notify };
            }
            "notify-on-command-finish-after" => {
                let parsed = if value.is_empty() {
                    Some(AFTER_MS)
                } else {
                    crate::resize_overlay::duration_ms(value)
                };
                let Some(after) = parsed else {
                    return false;
                };
                self.after_ms = after;
            }
            "bell-features" => {
                let d = Bell::DEFAULT;
                let Some([system, audio, attention, title, border]) = packed(
                    value,
                    [d.system, d.audio, d.attention, d.title, d.border],
                    ["system", "audio", "attention", "title", "border"],
                ) else {
                    return false;
                };
                self.bell = Bell {
                    system,
                    audio,
                    attention,
                    title,
                    border,
                };
            }
            "bell-audio-path" => {
                self.audio_path = (!value.is_empty()).then(|| value.into());
            }
            "bell-audio-volume" => {
                let Some(volume) = (if value.is_empty() {
                    Some(AUDIO_VOLUME)
                } else {
                    value.parse::<f64>().ok().filter(|v| v.is_finite())
                }) else {
                    return false;
                };
                self.audio_volume = volume;
            }
            _ => return false,
        }
        true
    }
    /// The effective values, as `+show-config` lists them.
    #[must_use]
    pub fn entries(&self) -> Vec<(String, String)> {
        let list = |fields: &[(&str, bool)]| {
            fields
                .iter()
                .map(|(name, on)| {
                    if *on {
                        String::from(*name)
                    } else {
                        format!("no-{name}")
                    }
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        let b = self.bell;
        alloc::vec![
            ("notify-on-command-finish".into(), self.when.name().into()),
            (
                "notify-on-command-finish-action".into(),
                list(&[("bell", self.action.bell), ("notify", self.action.notify)]),
            ),
            (
                "notify-on-command-finish-after".into(),
                duration(self.after_ms),
            ),
            (
                "bell-features".into(),
                list(&[
                    ("system", b.system),
                    ("audio", b.audio),
                    ("attention", b.attention),
                    ("title", b.title),
                    ("border", b.border),
                ]),
            ),
            (
                "bell-audio-path".into(),
                self.audio_path.clone().unwrap_or_default(),
            ),
            ("bell-audio-volume".into(), format!("{}", self.audio_volume)),
        ]
    }
    /// `bell-audio-volume` clamped to 0..1 (Ghostty's `std.math.clamp`), in
    /// thousandths as MCI's `setaudio volume` takes it.
    #[must_use]
    pub fn volume_per_mille(&self) -> u32 {
        // Clamped to 0..=1000 first, so the cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let per_mille = (self.audio_volume.clamp(0.0, 1.0) * 1000.0 + 0.5) as u32;
        per_mille
    }
    /// What a finished command does, as GTK's `Surface.commandFinished`
    /// decides it. `focused`: its surface has the keyboard focus. A command
    /// must have run longer than `notify-on-command-finish-after`, and
    /// `never` and `unfocused` hold it back.
    ///
    /// `next`: "Notify on Next Command Finish" was on (the caller turns it
    /// off for every finished command). Ghostty lets it override only
    /// `never` and `unfocused`, which with its default action (`bell`) and
    /// threshold usually shows nothing. In Voyager7 the user asked to be
    /// told: it always sends a desktop notification, plus the configured
    /// bell, however short the command was.
    #[must_use]
    pub fn actions(&self, finished: Finished, focused: bool, next: bool) -> Actions {
        if next {
            return Actions {
                notify: true,
                ..self.action
            };
        }
        let none = Actions::default();
        if self.when == When::Never || (self.when == When::Unfocused && focused) {
            return none;
        }
        if finished.duration_ms <= self.after_ms {
            return none;
        }
        self.action
    }
}

/// A finished command: its exit code and how long it ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finished {
    /// The shell's exit code as Ghostty keeps it: one byte, and 1 for a
    /// code outside 0..=255. None when the shell sent no code (cmd).
    pub exit_code: Option<u8>,
    pub duration_ms: u64,
}
impl Finished {
    /// Ghostty's notification title.
    #[must_use]
    pub fn title(&self) -> &'static str {
        match self.exit_code {
            None => "Command Finished",
            Some(0) => "Command Succeeded",
            Some(_) => "Command Failed",
        }
    }
    /// Ghostty's notification body, the duration rounded down to
    /// milliseconds.
    #[must_use]
    pub fn body(&self) -> String {
        let took = duration(self.duration_ms);
        match self.exit_code {
            None => format!("Command took {took}."),
            Some(code) => format!("Command took {took} and exited with code {code}."),
        }
    }
}

/// Ghostty's `Duration.format` at millisecond precision: each unit from
/// years to milliseconds that the value reaches, largest first, separated by
/// spaces ("1m 5s 230ms"). Zero is empty, as in Ghostty.
#[must_use]
pub fn duration(ms: u64) -> String {
    const UNITS: [(&str, u64); 7] = [
        ("y", 365 * 86_400_000),
        ("w", 7 * 86_400_000),
        ("d", 86_400_000),
        ("h", 3_600_000),
        ("m", 60_000),
        ("s", 1_000),
        ("ms", 1),
    ];
    let mut text = String::new();
    let mut value = ms;
    for (name, factor) in UNITS {
        if value >= factor {
            if !text.is_empty() {
                text.push(' ');
            }
            let _ = write!(text, "{}{name}", value / factor);
            value %= factor;
        }
    }
    text
}

/// One OSC 133 step a shell reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// `A`, `N` or `P`: a prompt starts.
    Prompt,
    /// `B` or `I`: the user can type the command.
    Input,
    /// `C`: the command runs.
    Output,
    /// `D`, with its exit code if the shell sent one.
    End(Option<i32>),
}

/// A surface's command clock (Ghostty's `Surface.command_timer`): `C` starts
/// it (again), `D` stops it and reports the command; a `D` without a `C`
/// reports nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timer {
    started: Option<u64>,
}
impl Timer {
    /// Apply `mark` at `now` (milliseconds); a finished command on `D`.
    pub fn mark(&mut self, mark: Mark, now: u64) -> Option<Finished> {
        match mark {
            Mark::Output => self.started = Some(now),
            Mark::End(code) => {
                let started = self.started.take()?;
                return Some(Finished {
                    // Ghostty: "exit codes are really bytes"; others become 1.
                    exit_code: code.map(|c| u8::try_from(c).unwrap_or(1)),
                    duration_ms: now.saturating_sub(started),
                });
            }
            Mark::Prompt | Mark::Input => {}
        }
        None
    }
}

/// Ghostty rings a surface's bell at most once per 100 ms (`Surface.zig`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BellLimit {
    last: Option<u64>,
}
impl BellLimit {
    pub const INTERVAL_MS: u64 = 100;
    /// Whether a bell at `now` rings.
    pub fn ring(&mut self, now: u64) -> bool {
        if self
            .last
            .is_some_and(|last| now.saturating_sub(last) < Self::INTERVAL_MS)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}
