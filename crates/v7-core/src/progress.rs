//! Program progress reports: the `ConEmu` OSC 9;4 protocol that Ghostty and
//! Windows Terminal support, and `ConEmu`'s percentage in the console title.
//!
//! What each state shows follows Ghostty (GTK `Surface.setProgressReport`,
//! macOS `SurfaceProgressBar`): a value fills the bar, a missing value bounces
//! a quarter-width segment, error is red, pause is amber, and every report
//! disappears fifteen seconds after the program's last update. The host keeps
//! one `Progress` per terminal; time is any monotonic millisecond clock.

/// Ghostty removes a report the program stopped updating after 15 seconds.
pub const TIMEOUT_MS: u64 = 15_000;
/// One sweep of the bouncing segment, as in Ghostty's macOS bar (1.2 s).
pub const SWEEP_MS: u64 = 1_200;

/// OSC 9;4 states (`ESC ] 9 ; 4 ; st ; pr ST`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Remove,
    Set,
    Error,
    Indeterminate,
    Pause,
}

/// One OSC 9;4 report: its state and the optional percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    pub state: State,
    pub value: Option<u8>,
}
impl Report {
    /// From libghostty-vt's `GhosttyTerminalProgressReport`: state 0 to 4 and
    /// a 0 to 100 percentage, or -1 when the program sent none.
    #[must_use]
    pub fn from_c(state: u32, progress: i8) -> Option<Self> {
        let state = match state {
            0 => State::Remove,
            1 => State::Set,
            2 => State::Error,
            3 => State::Indeterminate,
            4 => State::Pause,
            _ => return None,
        };
        let value = u8::try_from(progress).ok().filter(|v| *v <= 100);
        Some(Self { state, value })
    }
}

/// Colour family of a visible report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Error,
    Paused,
}

/// What a terminal shows: a tone and a percentage, or `None` to bounce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub tone: Tone,
    pub value: Option<u8>,
}

/// The progress state of one terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    shown: Option<Shown>,
    /// Clock of the last report, for the timeout.
    updated: u64,
    /// Clock when the bar started bouncing, for the animation phase.
    since: u64,
}
impl Progress {
    /// Apply a report at `now`; returns whether what is shown changed.
    /// # Panics
    /// Never: a shown value is always a percentage.
    pub fn report(&mut self, report: Report, now: u64) -> bool {
        let previous = self.shown;
        self.shown = match report.state {
            State::Remove => None,
            State::Set => Some(Shown {
                tone: Tone::Normal,
                value: report.value,
            }),
            State::Error => Some(Shown {
                tone: Tone::Error,
                value: report.value,
            }),
            State::Indeterminate => Some(Shown {
                tone: Tone::Normal,
                value: None,
            }),
            // GTK keeps the bar's last fraction; macOS shows a full bar.
            State::Pause => Some(Shown {
                tone: Tone::Paused,
                value: report
                    .value
                    .or(previous.and_then(|p| p.value))
                    .or(Some(100)),
            }),
        };
        let bouncing = |s: Option<Shown>| s.is_some_and(|s| s.value.is_none());
        if bouncing(self.shown) && !bouncing(previous) {
            self.since = now;
        }
        self.updated = now;
        if let Some(shown) = self.shown {
            assert!(shown.value.is_none_or(|v| v <= 100));
        }
        self.shown != previous
    }
    /// Remove a report older than `TIMEOUT_MS`; returns whether it was removed.
    pub fn expire(&mut self, now: u64) -> bool {
        match self.deadline() {
            Some(deadline) if now >= deadline => self.clear(),
            _ => false,
        }
    }
    /// Remove any report; returns whether one was shown.
    pub fn clear(&mut self) -> bool {
        self.shown.take().is_some()
    }
    #[must_use]
    pub fn shown(&self) -> Option<Shown> {
        self.shown
    }
    /// When the shown report times out.
    #[must_use]
    pub fn deadline(&self) -> Option<u64> {
        self.shown.map(|_| self.updated.saturating_add(TIMEOUT_MS))
    }
    /// Clock when the current bounce started.
    #[must_use]
    pub fn since(&self) -> u64 {
        self.since
    }
}

/// Position of the bouncing segment, 0 at the left and 1 at the right, after
/// `elapsed` milliseconds: a sine ease in and out, `SWEEP_MS` each way.
#[must_use]
pub fn bounce(elapsed: u64) -> f32 {
    let phase = elapsed % (SWEEP_MS * 2);
    let sweep = if phase < SWEEP_MS {
        phase
    } else {
        SWEEP_MS * 2 - phase
    };
    // Exact for the bounded phase: below 2^24.
    #[allow(clippy::cast_precision_loss)]
    let t = sweep as f32 / SWEEP_MS as f32;
    let position = 0.5 - 0.5 * libm::cosf(core::f32::consts::PI * t);
    position.clamp(0.0, 1.0)
}

/// The filled span `(x, width)` of a bar `width` pixels wide.
#[must_use]
pub fn bar(shown: Shown, width: u32, elapsed: u64) -> (u32, u32) {
    if let Some(value) = shown.value {
        let filled = u64::from(width) * u64::from(value.min(100)) / 100;
        return (0, u32::try_from(filled).unwrap_or(width));
    }
    let segment = width / 4;
    let travel = width - segment;
    // Bounded by `travel`, a u32.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let x = libm::roundf(bounce(elapsed) * travel as f32) as u32;
    (x.min(travel), segment)
}

/// `ITaskbarList3::SetProgressState` flags and the value out of 100.
/// No progress is `TBPF_NOPROGRESS`; a bounce is `TBPF_INDETERMINATE`; an
/// error without a value fills the button red.
#[must_use]
pub fn taskbar(shown: Option<Shown>) -> (u32, u8) {
    let Some(shown) = shown else {
        return (0, 0);
    };
    match (shown.tone, shown.value) {
        (Tone::Normal, None) => (1, 0),
        (Tone::Normal, Some(value)) => (2, value),
        (Tone::Error, value) => (4, value.unwrap_or(100)),
        (Tone::Paused, value) => (8, value.unwrap_or(100)),
    }
}

/// The one report a window stands for (its taskbar button): the active tab's,
/// else the first background error, else the first running background tab,
/// else the first paused one.
#[must_use]
pub fn window(active: Option<Shown>, background: &[Option<Shown>]) -> Option<Shown> {
    if active.is_some() {
        return active;
    }
    for tone in [Tone::Error, Tone::Normal, Tone::Paused] {
        if let Some(shown) = background.iter().flatten().find(|s| s.tone == tone) {
            return Some(*shown);
        }
    }
    None
}

/// `ConEmu`'s title progress: a title that starts or ends with `[N%]` or
/// `{N%}`, N one to three ASCII digits up to 100, set apart from the rest of
/// the title by whitespace. Far Manager writes `{35%} 7z.exe …`; `ConEmu`'s cmd
/// example is `title [35%] your title`; `copying [35%]` works too. A marker in
/// the middle of the title, or glued to other text, is an ordinary title.
#[must_use]
pub fn title(title: &str) -> Option<u8> {
    let bytes = title.as_bytes();
    let leading = (4..=6).find_map(|len| {
        if bytes.get(len).is_some_and(|b| !b.is_ascii_whitespace()) {
            return None;
        }
        marker(bytes.get(..len)?)
    });
    leading.or_else(|| {
        (4..=6).find_map(|len| {
            let start = bytes.len().checked_sub(len)?;
            let before = bytes.get(start.checked_sub(1)?)?;
            if !before.is_ascii_whitespace() {
                return None;
            }
            marker(bytes.get(start..)?)
        })
    })
}
/// Exactly `[N%]` or `{N%}`.
fn marker(bytes: &[u8]) -> Option<u8> {
    let (open, inner) = bytes.split_first()?;
    let close = match open {
        b'[' => b']',
        b'{' => b'}',
        _ => return None,
    };
    let (last, inner) = inner.split_last()?;
    let (percent, digits) = inner.split_last()?;
    if *last != close || *percent != b'%' || !(1..=3).contains(&digits.len()) {
        return None;
    }
    let mut value = 0_u16;
    for digit in digits {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = value * 10 + u16::from(digit - b'0');
    }
    u8::try_from(value).ok().filter(|v| *v <= 100)
}

/// What a terminal shows: an OSC 9;4 report wins over a title percentage,
/// which counts only when `titles` is enabled.
#[must_use]
pub fn effective(osc: Option<Shown>, title: Option<u8>, titles: bool) -> Option<Shown> {
    osc.or_else(|| {
        title.filter(|_| titles).map(|value| Shown {
            tone: Tone::Normal,
            value: Some(value),
        })
    })
}
