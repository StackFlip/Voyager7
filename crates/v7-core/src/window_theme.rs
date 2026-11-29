//! Ghostty's `window-theme`: light or dark for Voyager7's own windows and
//! controls (Settings, the Inspector, About, the command palette, menus,
//! prompts, notices and the title bars), never the terminal's colours.
//!
//! Values and the default are Ghostty's. `auto` follows the configured
//! terminal background as Ghostty's GTK front end does (perceived luminance
//! above one half is light). `system` follows Windows' app mode ("Choose your
//! default app mode", Windows 10 1809 and later; light before that). `ghostty`
//! (Ghostty paints the GTK header bar in the terminal colours, Linux only)
//! behaves as `auto` on Windows, where the tab strip already takes the
//! terminal colours.

/// The configuration key.
pub const KEY: &str = "window-theme";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowTheme {
    #[default]
    Auto,
    System,
    Light,
    Dark,
    Ghostty,
}

/// What the Settings editor offers, with labels (owner, 2026-11-29):
/// Automatic (Ghostty's default), Windows theme, Dark and Light. `ghostty`
/// still parses and shows as Automatic, which it behaves as on Windows.
pub const CHOICES: [(&str, &str); 4] = [
    ("auto", "Automatic"),
    ("system", "Windows theme"),
    ("dark", "Dark"),
    ("light", "Light"),
];

impl WindowTheme {
    /// Parse a value; empty resets to the default, `auto`.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "" | "auto" => Self::Auto,
            "system" => Self::System,
            "light" => Self::Light,
            "dark" => Self::Dark,
            "ghostty" => Self::Ghostty,
            _ => return None,
        })
    }
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Ghostty => "ghostty",
        }
    }
    /// Every value, in Ghostty's order.
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::System,
        Self::Light,
        Self::Dark,
        Self::Ghostty,
    ];
    /// Whether Voyager7's windows are dark, given the configured terminal
    /// background and whether Windows' app mode is dark.
    #[must_use]
    pub fn dark(self, background: [u8; 3], system_dark: bool) -> bool {
        match self {
            Self::Auto | Self::Ghostty => !light_background(background),
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
    /// The theme depends on Windows' app mode, so a system change matters.
    #[must_use]
    pub const fn follows_system(self) -> bool {
        matches!(self, Self::System)
    }
}

/// Ghostty's test: perceived luminance (0.299 R + 0.587 G + 0.114 B, each
/// channel 0..1) above 0.5 is a light background. Integer form: the
/// weighted sum over 255 000 compared with one half.
#[must_use]
pub fn light_background([red, green, blue]: [u8; 3]) -> bool {
    let sum = 299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue);
    // sum / (1000 * 255) > 0.5
    sum * 2 > 1000 * 255
}
