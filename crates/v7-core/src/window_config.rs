//! Ghostty's window keys that map to a Windows window, with pinned
//! Ghostty's names, values and defaults (`Config.zig`): padding, the
//! initial size and position, decorations, new-tab placement, background
//! opacity and blur, close confirmation and saved window state.
//!
//! The layout maths here is Ghostty's (`renderer/size.zig`,
//! `Surface.scaledPadding`): padding is in points, scaled by the display
//! DPI and floored to whole pixels; the grid is what fits inside the
//! padding; balancing spreads the leftover pixels around the grid.
extern crate alloc;
use alloc::string::String;

/// Every key this module implements.
pub const KEYS: [&str; 18] = [
    "window-padding-x",
    "window-padding-y",
    "window-padding-balance",
    "window-padding-color",
    "window-width",
    "window-height",
    "window-position-x",
    "window-position-y",
    "window-decoration",
    "window-new-tab-position",
    "window-step-resize",
    "background-opacity",
    "background-opacity-cells",
    "background-blur",
    "confirm-close-surface",
    "window-save-state",
    "undo-timeout",
    SAVE_SCROLLBACK,
];
/// Voyager7's own key: saved window state keeps each terminal's recent
/// output (Windows Terminal does; Ghostty keeps none).
pub const SAVE_SCROLLBACK: &str = "v7-window-save-scrollback";
/// Ghostty's default padding on each side, in points.
pub const PADDING_DEFAULT: u32 = 2;
/// Ghostty's smallest `window-width` and `window-height` (finalize).
pub const WIDTH_MIN: u32 = 10;
pub const HEIGHT_MIN: u32 = 4;
/// Ghostty's `background-blur = true` intensity.
pub const BLUR_DEFAULT: u8 = 20;
/// Ghostty's `undo-timeout` default: 5 seconds.
pub const UNDO_TIMEOUT_MS: u64 = 5_000;
/// Padding past this many points is a typing mistake, never a layout: the
/// cap keeps every scaled side far inside `u32` at any DPI.
pub const PADDING_MAX: u32 = 10_000;

/// `window-padding-balance`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Balance {
    #[default]
    False,
    /// Balance, but cap the top so the first row stays near the top.
    True,
    /// Balance equally on all sides.
    Equal,
}
/// `window-padding-color`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaddingColor {
    #[default]
    Background,
    Extend,
    ExtendAlways,
}
/// `window-decoration`. On Windows `client` and `server` both keep the
/// normal frame; only `none` changes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Decoration {
    #[default]
    Auto,
    Client,
    Server,
    None,
}
/// `window-new-tab-position`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewTabPosition {
    #[default]
    Current,
    End,
}
/// `confirm-close-surface`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfirmClose {
    False,
    #[default]
    True,
    Always,
}
/// `window-save-state`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaveState {
    /// Saved when Windows ends the session (shut down, restart, sign out),
    /// as macOS saves a forcibly terminated app's windows.
    #[default]
    Default,
    Never,
    /// Also saved on every quit.
    Always,
}

#[allow(clippy::struct_excessive_bools)] // Independent user switches.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowConfig {
    /// `window-padding-x` (left, right) and `window-padding-y` (top,
    /// bottom), in points.
    pub padding_x: (u32, u32),
    pub padding_y: (u32, u32),
    pub balance: Balance,
    pub padding_color: PaddingColor,
    /// `window-width` and `window-height` in cells; 0 is unset.
    pub width: u32,
    pub height: u32,
    pub position_x: Option<i16>,
    pub position_y: Option<i16>,
    pub decoration: Decoration,
    pub new_tab_position: NewTabPosition,
    /// `window-step-resize`: sizing snaps to whole cells.
    pub step_resize: bool,
    /// `background-opacity`, clamped to 0..=1.
    pub opacity: f64,
    pub opacity_cells: bool,
    /// `background-blur` intensity; 0 is off.
    pub blur: u8,
    pub confirm_close: ConfirmClose,
    pub save_state: SaveState,
    pub undo_timeout_ms: u64,
    pub save_scrollback: bool,
}
impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            padding_x: (PADDING_DEFAULT, PADDING_DEFAULT),
            padding_y: (PADDING_DEFAULT, PADDING_DEFAULT),
            balance: Balance::False,
            padding_color: PaddingColor::Background,
            width: 0,
            height: 0,
            position_x: None,
            position_y: None,
            decoration: Decoration::Auto,
            new_tab_position: NewTabPosition::Current,
            step_resize: false,
            opacity: 1.0,
            opacity_cells: false,
            blur: 0,
            confirm_close: ConfirmClose::True,
            save_state: SaveState::Default,
            undo_timeout_ms: UNDO_TIMEOUT_MS,
            save_scrollback: true,
        }
    }
}

/// Ghostty's `parseBool` spellings; empty is `empty`.
fn boolean(value: &str, empty: bool) -> Option<bool> {
    match value {
        "" => Some(empty),
        "1" | "t" | "T" | "true" => Some(true),
        "0" | "f" | "F" | "false" => Some(false),
        _ => None,
    }
}
/// Ghostty's `WindowPadding`: `N` for both sides or `A,B`, whitespace
/// around each number allowed.
fn padding(value: &str) -> Option<(u32, u32)> {
    let number = |s: &str| {
        let s = s.trim_matches([' ', '\t']);
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<u32>().ok().filter(|v| *v <= PADDING_MAX)
    };
    if value.is_empty() {
        return Some((PADDING_DEFAULT, PADDING_DEFAULT));
    }
    if let Some((first, second)) = value.split_once(',') {
        return Some((number(first)?, number(second)?));
    }
    let both = number(value)?;
    Some((both, both))
}
fn whole(value: &str) -> Option<u32> {
    if value.is_empty() {
        return Some(0);
    }
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}
/// `?i16`: empty is unset.
fn position(value: &str) -> Result<Option<i16>, ()> {
    if value.is_empty() {
        return Ok(None);
    }
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(());
    }
    value.parse::<i16>().map(Some).map_err(|_| ())
}

/// The values Settings offers for a choice key of this module.
#[must_use]
pub fn choices(key: &str) -> &'static [&'static str] {
    match key {
        "window-padding-balance" => &["false", "true", "equal"],
        "window-padding-color" => &["background", "extend", "extend-always"],
        "window-decoration" => &["auto", "client", "server", "none"],
        "window-new-tab-position" => &["current", "end"],
        "confirm-close-surface" => &["true", "false", "always"],
        "window-save-state" => &["default", "never", "always"],
        _ => &[],
    }
}
/// Ghostty's `background-blur`: a boolean, a macOS glass name (blur
/// elsewhere) or an intensity from 0 to 255.
fn blur(value: &str) -> Option<u8> {
    if let Some(on) = boolean(value, false) {
        return Some(if on { BLUR_DEFAULT } else { 0 });
    }
    match value {
        "macos-glass-regular" | "macos-glass-clear" => Some(BLUR_DEFAULT),
        _ if value.bytes().all(|b| b.is_ascii_digit()) => value.parse().ok(),
        _ => None,
    }
}
fn opacity(value: &str) -> Option<f64> {
    if value.is_empty() {
        return Some(1.0);
    }
    let parsed = crate::number::float(value).filter(|v| v.is_finite())?;
    Some(parsed.clamp(0.0, 1.0))
}

impl WindowConfig {
    /// Apply one key; false for an unknown key or an invalid value, which
    /// keeps the previous value. An empty value restores the default.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        if key.starts_with("window-padding-")
            || key.starts_with("window-position-")
            || key == "window-width"
            || key == "window-height"
        {
            return self.set_layout(key, value);
        }
        let defaults = Self::default();
        match key {
            "window-decoration" => {
                self.decoration = match value {
                    "auto" => Decoration::Auto,
                    "client" => Decoration::Client,
                    "server" => Decoration::Server,
                    "none" => Decoration::None,
                    _ => match boolean(value, true) {
                        Some(true) => Decoration::Auto,
                        Some(false) => Decoration::None,
                        None => return false,
                    },
                };
            }
            "window-new-tab-position" => {
                self.new_tab_position = match value {
                    "" | "current" => NewTabPosition::Current,
                    "end" => NewTabPosition::End,
                    _ => return false,
                };
            }
            "window-step-resize" => match boolean(value, defaults.step_resize) {
                Some(on) => self.step_resize = on,
                None => return false,
            },
            "background-opacity" => match opacity(value) {
                Some(v) => self.opacity = v,
                None => return false,
            },
            "background-opacity-cells" => match boolean(value, defaults.opacity_cells) {
                Some(on) => self.opacity_cells = on,
                None => return false,
            },
            "background-blur" => match blur(value) {
                Some(v) => self.blur = v,
                None => return false,
            },
            _ => return self.set_closing(key, value),
        }
        true
    }
    /// Padding, size and position keys.
    fn set_layout(&mut self, key: &str, value: &str) -> bool {
        match key {
            "window-padding-x" | "window-padding-y" => {
                let Some(sides) = padding(value) else {
                    return false;
                };
                if key == "window-padding-x" {
                    self.padding_x = sides;
                } else {
                    self.padding_y = sides;
                }
            }
            "window-padding-balance" => {
                self.balance = match value {
                    "equal" => Balance::Equal,
                    _ => match boolean(value, false) {
                        Some(true) => Balance::True,
                        Some(false) => Balance::False,
                        None => return false,
                    },
                };
            }
            "window-padding-color" => {
                self.padding_color = match value {
                    "" | "background" => PaddingColor::Background,
                    "extend" => PaddingColor::Extend,
                    "extend-always" => PaddingColor::ExtendAlways,
                    _ => return false,
                };
            }
            "window-width" | "window-height" => {
                let Some(cells) = whole(value) else {
                    return false;
                };
                if key == "window-width" {
                    self.width = if cells == 0 { 0 } else { cells.max(WIDTH_MIN) };
                } else {
                    self.height = if cells == 0 { 0 } else { cells.max(HEIGHT_MIN) };
                }
            }
            "window-position-x" | "window-position-y" => {
                let Ok(at) = position(value) else {
                    return false;
                };
                if key == "window-position-x" {
                    self.position_x = at;
                } else {
                    self.position_y = at;
                }
            }
            _ => return false,
        }
        true
    }
    /// Close confirmation, saved state and undo keys.
    fn set_closing(&mut self, key: &str, value: &str) -> bool {
        match key {
            "confirm-close-surface" => {
                self.confirm_close = match value {
                    "always" => ConfirmClose::Always,
                    _ => match boolean(value, true) {
                        Some(true) => ConfirmClose::True,
                        Some(false) => ConfirmClose::False,
                        None => return false,
                    },
                };
            }
            "window-save-state" => {
                self.save_state = match value {
                    "" | "default" => SaveState::Default,
                    "never" => SaveState::Never,
                    "always" => SaveState::Always,
                    _ => return false,
                };
            }
            "undo-timeout" => {
                let parsed = if value.is_empty() {
                    Some(UNDO_TIMEOUT_MS)
                } else {
                    crate::resize_overlay::duration_ms(value)
                };
                match parsed {
                    Some(ms) => self.undo_timeout_ms = ms,
                    None => return false,
                }
            }
            SAVE_SCROLLBACK => match boolean(value, true) {
                Some(on) => self.save_scrollback = on,
                None => return false,
            },
            _ => return false,
        }
        true
    }
    /// The explicit padding in physical pixels at `dpi` (Ghostty's
    /// `scaledPadding`: points times DPI over 72, floored).
    /// # Panics
    /// Panics on a zero DPI.
    #[must_use]
    pub fn padding(&self, dpi: u32) -> Padding {
        assert!(dpi > 0);
        let scale = |points: u32| {
            let pixels = u64::from(points.min(PADDING_MAX)) * u64::from(dpi) / 72;
            u32::try_from(pixels).unwrap_or(u32::MAX)
        };
        Padding {
            left: scale(self.padding_x.0),
            right: scale(self.padding_x.1),
            top: scale(self.padding_y.0),
            bottom: scale(self.padding_y.1),
        }
    }
    /// The initial grid of a new window: both `window-width` and
    /// `window-height` set, else None (Ghostty ignores one alone).
    #[must_use]
    pub fn initial_grid(&self) -> Option<(u16, u16)> {
        if self.width == 0 || self.height == 0 {
            return None;
        }
        Some((
            u16::try_from(self.width).unwrap_or(u16::MAX),
            u16::try_from(self.height).unwrap_or(u16::MAX),
        ))
    }
    /// The initial window position, both keys set, else None.
    #[must_use]
    pub fn initial_position(&self) -> Option<(i32, i32)> {
        Some((i32::from(self.position_x?), i32::from(self.position_y?)))
    }
    /// Whether the window background is see-through.
    #[must_use]
    pub fn translucent(&self) -> bool {
        self.opacity < 1.0
    }
    /// What `+show-config` and Settings show as the defaults.
    #[must_use]
    pub fn entries(&self) -> alloc::vec::Vec<(String, String)> {
        use alloc::format;
        let sides = |s: (u32, u32)| {
            if s.0 == s.1 {
                format!("{}", s.0)
            } else {
                format!("{},{}", s.0, s.1)
            }
        };
        let optional = |v: Option<i16>| v.map_or_else(String::new, |v| format!("{v}"));
        let blur = match self.blur {
            0 => String::from("false"),
            BLUR_DEFAULT => String::from("true"),
            v => format!("{v}"),
        };
        let values = [
            sides(self.padding_x),
            sides(self.padding_y),
            self.balance.name().into(),
            self.padding_color.name().into(),
            format!("{}", self.width),
            format!("{}", self.height),
            optional(self.position_x),
            optional(self.position_y),
            self.decoration.name().into(),
            self.new_tab_position.name().into(),
            format!("{}", self.step_resize),
            format!("{}", self.opacity),
            format!("{}", self.opacity_cells),
            blur,
            self.confirm_close.name().into(),
            self.save_state.name().into(),
            crate::command_finish::duration(self.undo_timeout_ms),
            format!("{}", self.save_scrollback),
        ];
        KEYS.iter()
            .zip(values)
            .map(|(key, value)| (String::from(*key), value))
            .collect()
    }
}

impl Balance {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::False => "false",
            Self::True => "true",
            Self::Equal => "equal",
        }
    }
}
impl PaddingColor {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Background => "background",
            Self::Extend => "extend",
            Self::ExtendAlways => "extend-always",
        }
    }
}
impl Decoration {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Client => "client",
            Self::Server => "server",
            Self::None => "none",
        }
    }
}
impl NewTabPosition {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::End => "end",
        }
    }
}
impl ConfirmClose {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::False => "false",
            Self::True => "true",
            Self::Always => "always",
        }
    }
}
impl SaveState {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Never => "never",
            Self::Always => "always",
        }
    }
}

/// Padding around a grid in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Padding {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}
impl Padding {
    #[must_use]
    pub const fn horizontal(self) -> u32 {
        self.left.saturating_add(self.right)
    }
    #[must_use]
    pub const fn vertical(self) -> u32 {
        self.top.saturating_add(self.bottom)
    }
}

/// The grid that fits `pane` inside `padding` with `cell`-sized cells:
/// at least one cell each way (Ghostty's `Size.grid`), at most `max`.
/// # Panics
/// Panics on an empty cell.
#[must_use]
pub fn grid(pane: (u32, u32), cell: (u32, u32), padding: Padding, max: (u16, u16)) -> (u16, u16) {
    assert!(cell.0 > 0);
    assert!(cell.1 > 0);
    let columns = (pane.0.saturating_sub(padding.horizontal()) / cell.0).clamp(1, u32::from(max.0));
    let rows = (pane.1.saturating_sub(padding.vertical()) / cell.1).clamp(1, u32::from(max.1));
    (
        u16::try_from(columns).unwrap_or(max.0),
        u16::try_from(rows).unwrap_or(max.1),
    )
}

/// Where the grid's top-left cell goes in its pane: the explicit left and
/// top padding, or with balancing the leftover split around the grid
/// (Ghostty's `balancePadding`). `true` caps the top at half the
/// horizontal padding plus half a cell, moving the rest to the bottom.
#[must_use]
pub fn origin(
    pane: (u32, u32),
    cell: (u32, u32),
    grid: (u16, u16),
    explicit: Padding,
    balance: Balance,
) -> (u32, u32) {
    if balance == Balance::False {
        return (explicit.left, explicit.top);
    }
    let used_x = u32::from(grid.0).saturating_mul(cell.0);
    let used_y = u32::from(grid.1).saturating_mul(cell.1);
    let left = pane.0.saturating_sub(used_x) / 2;
    let mut top = pane.1.saturating_sub(used_y) / 2;
    if balance == Balance::True {
        let max_top = (explicit.left + explicit.right + cell.0) / 2;
        top = top.min(max_top);
    }
    (left, top)
}

/// A new window's terminal area for `grid` cells: the cells plus padding.
#[must_use]
pub fn client_size(grid: (u16, u16), cell: (u32, u32), padding: Padding) -> (u32, u32) {
    (
        u32::from(grid.0)
            .saturating_mul(cell.0)
            .saturating_add(padding.horizontal()),
        u32::from(grid.1)
            .saturating_mul(cell.1)
            .saturating_add(padding.vertical()),
    )
}

/// `window-step-resize`: a terminal area snapped down to whole cells past
/// the padding, never below one cell.
#[must_use]
pub fn step(size: (u32, u32), cell: (u32, u32), padding: Padding) -> (u32, u32) {
    let fitted = grid(size, cell, padding, (u16::MAX, u16::MAX));
    client_size(fitted, cell, padding)
}
