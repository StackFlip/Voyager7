//! Ghostty's manual titles: `prompt_surface_title`, `prompt_tab_title`,
//! `prompt_window_title` and `set_surface_title:`, `set_tab_title:`,
//! `set_window_title:` (Ghostty's GTK app runtime is the reference).
//!
//! - A prompt's title is an override: it wins over every title the program
//!   sets (OSC 0/2) until it is cleared. An empty prompt clears it, restoring
//!   the program's title ("Leave blank to restore the default title").
//! - `set_tab_title:` and `set_window_title:` set the same overrides as their
//!   prompts; empty clears them.
//! - `set_surface_title:` is not an override: Ghostty hands it to the surface
//!   as if the program had set it, so the program's next title replaces it.
//!   With a static `title` (configuration or `--title`) Ghostty ignores
//!   program titles, so it stays until a reload re-applies the static title.
//! - A tab shows its tab override, else its surface override, else the
//!   program's title. A window shows its own override, else its active tab's
//!   title. A Voyager7 tab is one surface, so the two tab-level overrides only
//!   differ in precedence.
//!
//! Progress parsing (`ConEmu`'s `[N%]` titles) reads the terminal's own title,
//! never these.
extern crate alloc;
use alloc::string::String;

/// Longest manual title in bytes, whole characters kept. Windows' own
/// `title` command accepts far less; this only bounds memory.
pub const TITLE_MAX: usize = 1024;

/// Which title an action changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleTarget {
    Surface,
    Tab,
    Window,
}
impl TitleTarget {
    /// The prompt's heading, as Ghostty's `TitleDialog` names it.
    #[must_use]
    pub fn heading(self) -> &'static str {
        match self {
            Self::Surface => "Change Terminal Title",
            Self::Tab => "Change Tab Title",
            Self::Window => "Change Window Title",
        }
    }
}
/// The prompt's explanation, from Ghostty's `title-dialog.blp`.
pub const PROMPT_BODY: &str = "Leave blank to restore the default title.";

/// A manual title as stored: None when empty (cleared), else at most
/// [`TITLE_MAX`] bytes.
/// # Panics
/// Never: the cut is on a character boundary within [`TITLE_MAX`].
#[must_use]
pub fn manual(title: &str) -> Option<String> {
    if title.is_empty() {
        return None;
    }
    let mut end = title.len().min(TITLE_MAX);
    while !title.is_char_boundary(end) {
        end -= 1;
    }
    let kept = title.get(..end)?;
    assert!(kept.len() <= TITLE_MAX);
    Some(kept.into())
}

/// What the program's title is this frame, before the overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program<'a> {
    /// A static `title`: shown as it is.
    Static(&'a str),
    /// A title the program (or `set_surface_title:`) set: resolved like an
    /// OSC title (an empty one falls back to the directory or "Voyager7").
    Set(&'a str),
    /// Unchanged since the static title was removed: keep what is shown until
    /// the program sends a title again.
    Keep,
}

/// One tab's manual titles.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TabTitles {
    /// `prompt_surface_title`.
    surface: Option<String>,
    /// `prompt_tab_title`, `set_tab_title:`.
    tab: Option<String>,
    /// `set_surface_title:` and the terminal's title serial when it was set:
    /// a newer title event from the program replaces it.
    set: Option<(String, u64)>,
    /// The title serial while a static title was shown.
    frozen: Option<u64>,
}
impl TabTitles {
    /// Apply a prompt's answer or `set_tab_title:`; empty clears.
    pub fn set_override(&mut self, target: TitleTarget, title: &str) {
        let title = manual(title);
        match target {
            TitleTarget::Surface => self.surface = title,
            TitleTarget::Tab => self.tab = title,
            TitleTarget::Window => {}
        }
    }
    /// `set_surface_title:`, as if the program set `title` now. The
    /// terminal's current title serial is `serial`.
    pub fn set_program(&mut self, title: &str, serial: u64) {
        let mut kept = manual(title).unwrap_or_default();
        kept.shrink_to_fit();
        self.set = Some((kept, serial));
    }
    /// A reload re-applies a static title over `set_surface_title:`.
    pub fn reload(&mut self, fixed: bool) {
        if fixed {
            self.set = None;
        }
    }
    /// The program's title for this frame. `fixed` is the static title,
    /// `osc` the terminal's title and `serial` its title serial.
    pub fn program<'a>(
        &'a mut self,
        fixed: Option<&'a str>,
        osc: &'a str,
        serial: u64,
    ) -> Program<'a> {
        if let Some((_, at)) = &mut self.set {
            if fixed.is_some() {
                // Program titles are ignored while a static title is set.
                *at = serial;
            }
            if *at != serial {
                self.set = None;
            }
        }
        if let Some((text, _)) = &self.set {
            self.frozen = None;
            return Program::Set(text);
        }
        if let Some(fixed) = fixed {
            self.frozen = Some(serial);
            return Program::Static(fixed);
        }
        // Removing a static title waits for the next OSC title, including a
        // repeated value or an empty reset, rather than reviving ignored OSCs.
        if self.frozen == Some(serial) {
            return Program::Keep;
        }
        self.frozen = None;
        Program::Set(osc)
    }
    /// What the tab shows: the tab override, else the surface override, else
    /// the program's (resolved) title.
    #[must_use]
    pub fn shown<'a>(&'a self, program: &'a str) -> &'a str {
        self.tab
            .as_deref()
            .or(self.surface.as_deref())
            .unwrap_or(program)
    }
    /// `copy_title_to_clipboard`: the surface override, else the program's
    /// raw title (`set_surface_title:` while current, else `osc`). Empty
    /// copies nothing.
    #[must_use]
    pub fn copy<'a>(&'a self, osc: &'a str, serial: u64) -> &'a str {
        if let Some(title) = &self.surface {
            return title;
        }
        match &self.set {
            Some((text, at)) if *at == serial => text,
            _ => osc,
        }
    }
    /// The prompt's initial text: the target's override, else what it shows.
    /// `program` is the resolved program title.
    #[must_use]
    pub fn initial<'a>(&'a self, target: TitleTarget, program: &'a str) -> &'a str {
        match target {
            TitleTarget::Surface => self.surface.as_deref().unwrap_or(program),
            TitleTarget::Tab | TitleTarget::Window => self.shown(program),
        }
    }
}
/// A window's title: its override, else the active tab's title.
#[must_use]
pub fn window<'a>(manual: Option<&'a str>, tab: &'a str) -> &'a str {
    manual.unwrap_or(tab)
}

/// `title` for text Windows 7 and 8 draw themselves (the caption, the
/// taskbar): GDI there draws a box for an emoji outside the Basic
/// Multilingual Plane (🛰️, 🔔), so those go, with their variation selectors
/// and joiners, and the spaces they leave doubled are closed up.
#[must_use]
pub fn without_emoji(title: &str) -> alloc::borrow::Cow<'_, str> {
    let emoji = |c: char| {
        matches!(
            c,
            '\u{1f000}'..='\u{1faff}' | '\u{fe0f}' | '\u{200d}' | '\u{20e3}'
        )
    };
    if !title.chars().any(emoji) {
        return alloc::borrow::Cow::Borrowed(title);
    }
    let mut text = String::with_capacity(title.len());
    let mut dropped = false;
    for c in title.chars() {
        if emoji(c) {
            dropped = true;
            continue;
        }
        // The space after a dropped emoji, where one is already there.
        if c == ' ' && dropped && (text.is_empty() || text.ends_with(' ')) {
            dropped = false;
            continue;
        }
        dropped = false;
        text.push(c);
    }
    let length = text.trim_end().len();
    text.truncate(length);
    alloc::borrow::Cow::Owned(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_titles_drop_emoji_gdi_cannot_draw() {
        assert_eq!(
            without_emoji("\u{1f6f0}\u{fe0f} Voyager7 Theme Preview \u{1f6f0}\u{fe0f}"),
            "Voyager7 Theme Preview"
        );
        assert_eq!(without_emoji("\u{1f514} make  x"), "make  x");
        assert!(matches!(
            without_emoji("cmd \u{2014} ✓"),
            alloc::borrow::Cow::Borrowed(_)
        ));
    }

    /// The tab title for one frame, resolving the program's title like the
    /// app does (an empty title falls back to "Voyager7").
    fn frame(
        titles: &mut TabTitles,
        shown: &mut String,
        fixed: Option<&str>,
        osc: &str,
        serial: u64,
    ) -> String {
        match titles.program(fixed, osc, serial) {
            Program::Static(t) => *shown = t.into(),
            Program::Set(t) => {
                *shown = if t.is_empty() {
                    "Voyager7".into()
                } else {
                    t.into()
                }
            }
            Program::Keep => {}
        }
        titles.shown(shown).into()
    }

    #[test]
    fn program_title_without_manual_titles() {
        let (mut t, mut p) = (TabTitles::default(), String::new());
        assert_eq!(frame(&mut t, &mut p, None, "", 0), "Voyager7");
        assert_eq!(frame(&mut t, &mut p, None, "vim", 1), "vim");
        assert_eq!(t.copy("vim", 1), "vim");
        assert_eq!(t.copy("", 2), "");
    }

    #[test]
    fn a_prompt_overrides_later_program_titles_until_cleared() {
        let (mut t, mut p) = (TabTitles::default(), String::new());
        assert_eq!(frame(&mut t, &mut p, None, "pwsh", 1), "pwsh");
        t.set_override(TitleTarget::Tab, "build");
        assert_eq!(frame(&mut t, &mut p, None, "pwsh", 1), "build");
        // A new OSC title arrives: the manual title stays.
        assert_eq!(frame(&mut t, &mut p, None, "vim notes.txt", 2), "build");
        // The program's title still tracks underneath.
        assert_eq!(p, "vim notes.txt");
        // Empty restores the program's current title.
        t.set_override(TitleTarget::Tab, "");
        assert_eq!(
            frame(&mut t, &mut p, None, "vim notes.txt", 2),
            "vim notes.txt"
        );
    }

    #[test]
    fn tab_override_wins_over_surface_override() {
        let (mut t, mut p) = (TabTitles::default(), String::new());
        t.set_override(TitleTarget::Surface, "terminal");
        assert_eq!(frame(&mut t, &mut p, None, "cmd", 1), "terminal");
        t.set_override(TitleTarget::Tab, "tab");
        assert_eq!(frame(&mut t, &mut p, None, "cmd", 2), "tab");
        t.set_override(TitleTarget::Tab, "");
        assert_eq!(frame(&mut t, &mut p, None, "cmd", 2), "terminal");
        t.set_override(TitleTarget::Surface, "");
        assert_eq!(frame(&mut t, &mut p, None, "cmd", 2), "cmd");
        // A window target never changes a tab.
        let before = t.clone();
        t.set_override(TitleTarget::Window, "window");
        assert_eq!(t, before);
        assert_eq!(frame(&mut t, &mut p, None, "cmd", 2), "cmd");
    }

    #[test]
    fn prompt_initial_text_follows_ghostty() {
        let mut t = TabTitles::default();
        assert_eq!(t.initial(TitleTarget::Surface, "pwsh"), "pwsh");
        assert_eq!(t.initial(TitleTarget::Tab, "pwsh"), "pwsh");
        t.set_override(TitleTarget::Surface, "term");
        assert_eq!(t.initial(TitleTarget::Surface, "pwsh"), "term");
        assert_eq!(t.initial(TitleTarget::Tab, "pwsh"), "term");
        t.set_override(TitleTarget::Tab, "tab");
        assert_eq!(t.initial(TitleTarget::Surface, "pwsh"), "term");
        assert_eq!(t.initial(TitleTarget::Tab, "pwsh"), "tab");
    }

    #[test]
    fn set_surface_title_acts_like_a_program_title() {
        let (mut t, mut p) = (TabTitles::default(), String::new());
        assert_eq!(frame(&mut t, &mut p, None, "pwsh", 4), "pwsh");
        t.set_program("logs", 4);
        assert_eq!(frame(&mut t, &mut p, None, "pwsh", 4), "logs");
        assert_eq!(t.copy("pwsh", 4), "logs");
        // The program's next title (even the same text) replaces it.
        assert_eq!(frame(&mut t, &mut p, None, "pwsh", 5), "pwsh");
        assert_eq!(t.copy("pwsh", 5), "pwsh");
        // Empty is an empty program title: the default title.
        t.set_program("", 5);
        assert_eq!(frame(&mut t, &mut p, None, "pwsh", 5), "Voyager7");
        assert_eq!(t.copy("pwsh", 5), "");
        // A manual override still wins over it.
        t.set_program("logs", 5);
        t.set_override(TitleTarget::Surface, "mine");
        assert_eq!(frame(&mut t, &mut p, None, "pwsh", 5), "mine");
        assert_eq!(t.copy("pwsh", 5), "mine");
    }

    #[test]
    fn static_titles_ignore_program_titles_but_not_manual_ones() {
        let (mut t, mut p) = (TabTitles::default(), String::new());
        assert_eq!(frame(&mut t, &mut p, Some("Fixed"), "pwsh", 1), "Fixed");
        assert_eq!(frame(&mut t, &mut p, Some("Fixed"), "vim", 2), "Fixed");
        t.set_override(TitleTarget::Tab, "manual");
        assert_eq!(frame(&mut t, &mut p, Some("Fixed"), "vim", 2), "manual");
        t.set_override(TitleTarget::Tab, "");
        // set_surface_title: replaces the static title, and the program's
        // ignored titles do not end it.
        t.set_program("set", 2);
        assert_eq!(frame(&mut t, &mut p, Some("Fixed"), "vim", 2), "set");
        assert_eq!(frame(&mut t, &mut p, Some("Fixed"), "top", 3), "set");
        // A reload re-applies the static title.
        t.reload(true);
        assert_eq!(frame(&mut t, &mut p, Some("Fixed"), "top", 3), "Fixed");
        // Without a static title a reload keeps set_surface_title:.
        t.set_program("again", 3);
        t.reload(false);
        assert_eq!(frame(&mut t, &mut p, None, "top", 3), "again");
    }

    #[test]
    fn removing_a_static_title_waits_for_the_next_program_title() {
        let (mut t, mut p) = (TabTitles::default(), String::new());
        assert_eq!(frame(&mut t, &mut p, Some("Fixed"), "old", 7), "Fixed");
        assert_eq!(frame(&mut t, &mut p, None, "old", 7), "Fixed");
        assert_eq!(frame(&mut t, &mut p, None, "old", 8), "old");
    }

    #[test]
    fn window_title_override() {
        assert_eq!(window(None, "tab"), "tab");
        assert_eq!(window(Some("win"), "tab"), "win");
        assert_eq!(manual(""), None);
        assert_eq!(manual("a").as_deref(), Some("a"));
    }

    #[test]
    fn manual_titles_are_bounded_on_a_character_boundary() {
        let long = "é".repeat(TITLE_MAX);
        let kept = manual(&long).unwrap();
        assert!(kept.len() <= TITLE_MAX);
        assert_eq!(kept.len(), TITLE_MAX);
        let odd = alloc::format!("a{long}");
        let kept = manual(&odd).unwrap();
        assert_eq!(kept.len(), TITLE_MAX - 1);
        let mut t = TabTitles::default();
        t.set_override(TitleTarget::Tab, &odd);
        assert_eq!(t.shown("x").len(), TITLE_MAX - 1);
    }

    #[test]
    fn headings_are_ghosttys() {
        assert_eq!(TitleTarget::Surface.heading(), "Change Terminal Title");
        assert_eq!(TitleTarget::Tab.heading(), "Change Tab Title");
        assert_eq!(TitleTarget::Window.heading(), "Change Window Title");
    }
}
