//! The category tree of the Settings window (layout A, owner-approved
//! 2026-11-29): each key belongs to exactly one category, and the tree only
//! filters the one compact Key / Value / Source list. "All settings" shows
//! every key.
//!
//! `Profiles` holds the shell-profile keys and is the slot for a dedicated
//! profile editor: a window may replace the list with its own editor for
//! this category (see `Category::custom`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Appearance,
    Font,
    Window,
    Tabs,
    Splits,
    Keybinds,
    Profiles,
    Notifications,
    Clipboard,
    Mouse,
    Terminal,
    /// Every key: the list without a category filter.
    All,
}

/// The tree, top to bottom; "All settings" last, below a rule.
pub const TREE: [Category; 12] = [
    Category::Appearance,
    Category::Font,
    Category::Window,
    Category::Tabs,
    Category::Splits,
    Category::Keybinds,
    Category::Profiles,
    Category::Notifications,
    Category::Clipboard,
    Category::Mouse,
    Category::Terminal,
    Category::All,
];

impl Category {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Font => "Font",
            Self::Window => "Window",
            Self::Tabs => "Tabs",
            Self::Splits => "Splits",
            Self::Keybinds => "Keybinds",
            Self::Profiles => "Profiles",
            Self::Notifications => "Notifications",
            Self::Clipboard => "Clipboard",
            Self::Mouse => "Mouse",
            Self::Terminal => "Terminal",
            Self::All => "All settings",
        }
    }
    /// Whether `key` is listed under this category.
    #[must_use]
    pub fn contains(self, key: &str) -> bool {
        self == Self::All || category(key) == self
    }
    /// A category whose pane is a dedicated editor instead of the key list:
    /// `Profiles`, the shell-profile editor (ADR 0013).
    #[must_use]
    pub const fn custom(self) -> bool {
        matches!(self, Self::Profiles)
    }
}

/// Which keys each category lists, in tree order.
pub const TABLE: [(Category, &[&str]); 10] = [
    (
        Category::Appearance,
        &[
            "window-theme",
            "theme",
            "background-opacity",
            "background-opacity-cells",
            "background-blur",
            "background",
            "foreground",
            "palette",
            "cursor-color",
            "cursor-text",
            "cursor-style",
            "cursor-style-blink",
            "cursor-opacity",
            "selection-foreground",
            "selection-background",
            "search-foreground",
            "search-background",
            "search-selected-foreground",
            "search-selected-background",
            "v7-legacy-default-colors",
        ],
    ),
    (
        Category::Font,
        &[
            "font-family",
            "font-size",
            "font-feature",
            "font-variation",
            "font-variation-bold",
            "font-variation-italic",
            "font-variation-bold-italic",
            "font-style",
            "font-style-bold",
            "font-style-italic",
            "font-style-bold-italic",
            "v7-nostalgia",
            "v7-nostalgia-font",
        ],
    ),
    (
        Category::Window,
        &[
            "class",
            "title",
            "quit-after-last-window-closed",
            "window-inherit-working-directory",
            "window-inherit-font-size",
            "window-width",
            "window-height",
            "window-position-x",
            "window-position-y",
            "window-padding-x",
            "window-padding-y",
            "window-padding-balance",
            "window-padding-color",
            "window-decoration",
            "window-step-resize",
            "confirm-close-surface",
            "window-save-state",
            "v7-window-save-scrollback",
            "undo-timeout",
            "resize-overlay",
            "resize-overlay-position",
            "resize-overlay-duration",
        ],
    ),
    (
        Category::Tabs,
        &[
            "window-show-tab-bar",
            "window-new-tab-position",
            "tab-inherit-working-directory",
            "v7-tab-animations",
            "v7-taskbar-tabs",
        ],
    ),
    (
        Category::Splits,
        &[
            "unfocused-split-opacity",
            "unfocused-split-fill",
            "split-divider-color",
            "split-inherit-working-directory",
            "split-preserve-zoom",
        ],
    ),
    (Category::Keybinds, &["keybind"]),
    (
        Category::Profiles,
        &[
            "command",
            "initial-command",
            "v7-profiles",
            "v7-profile-detect",
            "v7-profile-fragments",
            "v7-default-profile",
            "v7-profile-order",
            "v7-profile-name",
            "v7-profile-icon",
            "v7-profile-tab-color",
            "v7-profile-elevate",
            "v7-profile-hidden",
            "v7-profile-path-style",
        ],
    ),
    (
        Category::Notifications,
        &[
            "app-notifications",
            "notify-on-command-finish",
            "notify-on-command-finish-action",
            "notify-on-command-finish-after",
            "bell-features",
            "bell-audio-path",
            "bell-audio-volume",
            "progress-style",
            "v7-taskbar-progress",
            "v7-title-progress",
        ],
    ),
    (
        Category::Clipboard,
        &[
            "clipboard-read",
            "clipboard-write",
            "clipboard-write-limit-bytes",
            "clipboard-trim-trailing-spaces",
            "clipboard-paste-protection",
            "clipboard-paste-bracketed-safe",
            "v7-clipboard-paste-trim",
            "copy-on-select",
            "selection-clear-on-typing",
            "selection-clear-on-copy",
            "selection-word-chars",
        ],
    ),
    (
        Category::Mouse,
        &[
            "mouse-reporting",
            "mouse-shift-capture",
            "mouse-scroll-multiplier",
            "right-click-action",
            "focus-follows-mouse",
            "link-url",
            "link-osc8",
            "link-previews",
            "click-repeat-interval",
            "mouse-hide-while-typing",
        ],
    ),
];
/// The category of `key`. Keys the table does not name (a key added later)
/// land in `Terminal`, so they are never hidden; a test keeps every key
/// Settings edits named here.
#[must_use]
pub fn category(key: &str) -> Category {
    for (category, keys) in TABLE {
        if keys.contains(&key) {
            return category;
        }
    }
    Category::Terminal
}

/// Keys this table places in `Terminal` on purpose (the rest of `Terminal`
/// is the fallback for unnamed keys).
pub const TERMINAL: [&str; 15] = [
    "title-report",
    "vt-xt-checksum-report",
    "vt-xt-checksum-extension",
    "term",
    "scroll-to-bottom",
    "scrollback-limit-bytes",
    "scrollback-limit-lines",
    "env",
    "shell-integration",
    "shell-integration-features",
    "v7-conpty",
    "v7-win7-vt",
    "v7-default-terminal-exclude",
    "v7-bidi",
    "v7-bidi-base",
];

/// Whether a row shows for this category and lower-case filter text: the
/// filter searches the category, or every key under "All settings".
#[must_use]
pub fn shows(category: Category, key: &str, filter: &str) -> bool {
    category.contains(key) && key.contains(filter)
}
