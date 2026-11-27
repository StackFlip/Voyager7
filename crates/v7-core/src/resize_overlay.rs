//! Ghostty's resize overlay settings (`Config.zig`): `resize-overlay`,
//! `resize-overlay-position` and `resize-overlay-duration`, with Ghostty's
//! values, defaults and duration syntax. The overlay is a small label with a
//! surface's grid size ("80 x 24") shown when the surface changes size.
extern crate alloc;
use alloc::{format, string::String};

/// Every key this module implements.
pub const KEYS: [&str; 3] = [
    "resize-overlay",
    "resize-overlay-position",
    "resize-overlay-duration",
];
const DURATION_DEFAULT: u64 = 750;
const SHOWS: [(Show, &str); 3] = [
    (Show::Always, "always"),
    (Show::Never, "never"),
    (Show::AfterFirst, "after-first"),
];
const POSITIONS: [(Position, &str); 7] = [
    (Position::Center, "center"),
    (Position::TopLeft, "top-left"),
    (Position::TopCenter, "top-center"),
    (Position::TopRight, "top-right"),
    (Position::BottomLeft, "bottom-left"),
    (Position::BottomCenter, "bottom-center"),
    (Position::BottomRight, "bottom-right"),
];

/// `resize-overlay`: when the label shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Always,
    Never,
    /// Not for a surface's first size, only when it is resized later.
    AfterFirst,
}
/// `resize-overlay-position` in the surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Center,
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}
impl Position {
    /// Horizontal and vertical alignment: 0 start, 1 centre, 2 end (GTK's
    /// `halign`/`valign` for the label).
    #[must_use]
    pub fn align(self) -> (u8, u8) {
        match self {
            Self::Center => (1, 1),
            Self::TopLeft => (0, 0),
            Self::TopCenter => (1, 0),
            Self::TopRight => (2, 0),
            Self::BottomLeft => (0, 2),
            Self::BottomCenter => (1, 2),
            Self::BottomRight => (2, 2),
        }
    }
    /// Where a `size` label starts along a pane at `start`, `length` long,
    /// for one alignment; never before the pane.
    #[must_use]
    pub fn place(start: i32, length: i32, size: i32, align: u8) -> i32 {
        start + (length - size).max(0) * i32::from(align.min(2)) / 2
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResizeOverlay {
    pub show: Show,
    pub position: Position,
    /// `resize-overlay-duration` in milliseconds.
    pub duration_ms: u64,
}
impl Default for ResizeOverlay {
    fn default() -> Self {
        Self {
            show: Show::AfterFirst,
            position: Position::Center,
            duration_ms: DURATION_DEFAULT,
        }
    }
}
fn pick<T: Copy>(table: &[(T, &str)], value: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, name)| *name == value)
        .map(|(t, _)| *t)
}
fn name<T: PartialEq>(table: &[(T, &'static str)], value: &T) -> &'static str {
    table
        .iter()
        .find(|(t, _)| t == value)
        .map_or("", |(_, name)| name)
}
impl ResizeOverlay {
    /// Apply one key; false for an unknown key or an invalid value, which
    /// keeps the previous value. An empty value restores the default.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        let defaults = Self::default();
        let empty = value.is_empty();
        match key {
            "resize-overlay" => match pick(&SHOWS, value) {
                Some(show) => self.show = show,
                None if empty => self.show = defaults.show,
                None => return false,
            },
            "resize-overlay-position" => match pick(&POSITIONS, value) {
                Some(position) => self.position = position,
                None if empty => self.position = defaults.position,
                None => return false,
            },
            "resize-overlay-duration" => match duration_ms(value) {
                Some(duration) => self.duration_ms = duration,
                None if empty => self.duration_ms = defaults.duration_ms,
                None => return false,
            },
            _ => return false,
        }
        true
    }
    /// Whether a surface last sized `previous` (None: never) shows its label
    /// at `now`: only when the size changed, and its first size only with
    /// `always`.
    #[must_use]
    pub fn shows(&self, previous: Option<(u32, u32)>, now: (u32, u32)) -> bool {
        previous != Some(now)
            && match self.show {
                Show::Always => true,
                Show::Never => false,
                Show::AfterFirst => previous.is_some(),
            }
    }
    /// `resize-overlay-duration` as a timer interval (at most 24.8 days).
    #[must_use]
    pub fn timer_ms(&self) -> u32 {
        u32::try_from(self.duration_ms.min(0x7fff_ffff)).unwrap_or(0x7fff_ffff)
    }
    /// The effective values, as `+show-config` prints them.
    #[must_use]
    pub fn entries(&self) -> [(&'static str, String); 3] {
        [
            (KEYS[0], name(&SHOWS, &self.show).into()),
            (KEYS[1], name(&POSITIONS, &self.position).into()),
            (KEYS[2], format!("{}ms", self.duration_ms)),
        ]
    }
}
/// The label text: Ghostty GTK's "{columns} x {rows}".
#[must_use]
pub fn label((columns, rows): (u16, u16)) -> String {
    format!("{columns} x {rows}")
}
/// Ghostty's `Duration` syntax in whole milliseconds: numbers each followed
/// by a unit (`y`, `w`, `d`, `h`, `m`, `s`, `ms`, `us`/`µs`, `ns`), summed,
/// whitespace allowed between them; a bare number only when it is 0. The
/// sum saturates instead of overflowing.
#[must_use]
pub fn duration_ms(value: &str) -> Option<u64> {
    const UNITS: [(&str, u64); 10] = [
        ("y", 365 * 86_400_000_000_000),
        ("w", 7 * 86_400_000_000_000),
        ("d", 86_400_000_000_000),
        ("h", 3_600_000_000_000),
        ("m", 60_000_000_000),
        ("s", 1_000_000_000),
        ("ms", 1_000_000),
        ("µs", 1_000),
        ("us", 1_000),
        ("ns", 1),
    ];
    let mut rest = value;
    let mut total: Option<u64> = None;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
        if rest.is_empty() {
            break;
        }
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let number: u64 = rest.get(..digits)?.parse().ok()?;
        rest = rest.get(digits..)?;
        if rest.is_empty() {
            if number == 0 {
                total = Some(total.unwrap_or(0));
                break;
            }
            return None;
        }
        // The longest unit that matches, so `ms` is not `m`.
        let (length, factor) = UNITS
            .iter()
            .filter(|(unit, _)| rest.starts_with(unit))
            .map(|(unit, factor)| (unit.len(), *factor))
            .max_by_key(|(length, _)| *length)?;
        rest = rest.get(length..)?;
        total = Some(
            total
                .unwrap_or(0)
                .saturating_add(number.saturating_mul(factor)),
        );
    }
    total.map(|nanoseconds| nanoseconds / 1_000_000)
}
