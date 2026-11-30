//! The arithmetic behind Ghostty's tab, window and viewport actions, kept
//! apart from Win32 and the VT so it can be tested on any host.
extern crate alloc;
use crate::bindings::Action;
use alloc::vec::Vec;

/// Tabs `close_tab:other` or `close_tab:right` closes, highest index first
/// so earlier indices stay valid while closing.
#[must_use]
pub fn tabs_to_close(action: Action, active: usize, count: usize) -> Vec<usize> {
    let other = match action {
        Action::CloseOtherTabs => true,
        Action::CloseTabsRight => false,
        _ => return Vec::new(),
    };
    (0..count)
        .rev()
        .filter(|&i| i > active || (other && i < active))
        .collect()
}
/// The window `goto_window:next|previous` focuses, wrapping; None when this
/// is the only window.
#[must_use]
pub fn window_target(next: bool, index: usize, count: usize) -> Option<usize> {
    if count < 2 || index >= count {
        return None;
    }
    Some(if next {
        (index + 1) % count
    } else {
        (index + count - 1) % count
    })
}
/// The tab `goto_tab:N` selects: the Nth, or the last when there are fewer
/// (Ghostty's `selectTab`). None for an empty window.
#[must_use]
pub fn goto_target(n: u16, count: usize) -> Option<usize> {
    usize::from(n).min(count).checked_sub(1)
}
/// The position `move_tab:N` moves the active tab to, wrapping around.
#[must_use]
pub fn move_target(offset: i16, active: usize, count: usize) -> Option<usize> {
    let count = i64::try_from(count).ok().filter(|c| *c > 0)?;
    let active = i64::try_from(active).ok().filter(|a| *a < count)?;
    usize::try_from((active + i64::from(offset)).rem_euclid(count)).ok()
}
/// What a `performable:` binding's action depends on.
// Independent facts about one surface, read once per key.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default)]
pub struct State {
    pub tabs: usize,
    pub active: usize,
    pub selection: bool,
    /// A URL or hyperlink under the mouse; only asked for `CopyUrl`.
    pub link: bool,
    /// The surface has a search (a needle is set).
    pub search: bool,
    /// The surface's find bar is shown.
    pub find_bar: bool,
}
/// Whether `action` would do something now, Ghostty's test for a
/// `performable:` binding: copying needs a selection, tab actions another
/// tab to go to, `navigate_search` a search, and `end_search` a search or
/// (Voyager7) an open find bar. Actions with nothing to check can always run.
#[must_use]
pub fn performable(action: Action, state: State) -> bool {
    let other = |target: Option<usize>| target.is_some_and(|t| t != state.active);
    match action {
        Action::Copy
        | Action::CopyAs(_)
        | Action::AdjustSelection(_)
        | Action::ScrollToSelection
        | Action::SearchSelection => state.selection,
        Action::NavigateSearch(_) => state.search,
        Action::EndSearch => state.search || state.find_bar,
        Action::WriteFile(w) if w.source == crate::bindings::WriteSource::Selection => {
            state.selection
        }
        Action::CopyUrl => state.link,
        Action::NextTab | Action::PreviousTab | Action::MoveTabToNewWindow => state.tabs > 1,
        Action::LastTab => other(state.tabs.checked_sub(1)),
        Action::GotoTab(n) => other(goto_target(n, state.tabs)),
        Action::MoveTab(offset) => other(move_target(offset, state.active, state.tabs)),
        _ => true,
    }
}
/// Where a scroll action moves the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewport {
    Top,
    Bottom,
    /// Rows; negative is up.
    Delta(i64),
    /// Absolute row from the top of the scrollback.
    Row(u64),
    /// Shell prompts; negative is back.
    Prompts(i64),
}
/// The viewport move for a scroll action on a grid of `rows` rows: a page is
/// the row count, and a fraction of a page truncates toward zero (Ghostty).
#[must_use]
pub fn viewport(action: Action, rows: u16) -> Option<Viewport> {
    let rows = i64::from(rows);
    Some(match action {
        Action::ScrollToTop => Viewport::Top,
        Action::ScrollToBottom => Viewport::Bottom,
        Action::ScrollPageUp => Viewport::Delta(-rows),
        Action::ScrollPageDown => Viewport::Delta(rows),
        Action::ScrollPageLines(lines) => Viewport::Delta(lines.into()),
        Action::ScrollPageFractional(hundredths) => {
            Viewport::Delta(rows * i64::from(hundredths) / 100)
        }
        Action::ScrollToRow(row) => Viewport::Row(row.into()),
        Action::JumpToPrompt(prompts) => Viewport::Prompts(prompts.into()),
        _ => return None,
    })
}

/// Windows line endings for a text file a user opens in Notepad (Windows 7
/// Notepad shows LF-only files as one line). Existing CRLF pairs stay.
#[must_use]
pub fn windows_newlines(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 32);
    let mut previous = 0;
    for &byte in bytes {
        if byte == b'\n' && previous != b'\r' {
            out.push(b'\r');
        }
        out.push(byte);
        previous = byte;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    #[test]
    fn close_other_and_right_tabs() {
        assert_eq!(
            tabs_to_close(Action::CloseOtherTabs, 2, 5),
            vec![4, 3, 1, 0]
        );
        assert_eq!(tabs_to_close(Action::CloseTabsRight, 2, 5), vec![4, 3]);
        assert!(tabs_to_close(Action::CloseTabsRight, 4, 5).is_empty());
        assert!(tabs_to_close(Action::CloseOtherTabs, 0, 1).is_empty());
        assert!(tabs_to_close(Action::CloseTab, 0, 3).is_empty());
    }
    #[test]
    fn tab_targets_follow_ghostty() {
        // goto_tab past the last tab goes to the last one.
        assert_eq!(goto_target(1, 3), Some(0));
        assert_eq!(goto_target(3, 3), Some(2));
        assert_eq!(goto_target(8, 3), Some(2));
        assert_eq!(goto_target(1, 0), None);
        assert_eq!(move_target(1, 2, 3), Some(0));
        assert_eq!(move_target(-1, 0, 3), Some(2));
        assert_eq!(move_target(-7, 1, 3), Some(0));
        assert_eq!(move_target(1, 0, 0), None);
        assert_eq!(move_target(1, 3, 3), None);
    }
    #[test]
    fn performable_actions() {
        use crate::bindings::Adjust;
        let one = State {
            tabs: 1,
            ..State::default()
        };
        let three = State {
            tabs: 3,
            active: 2,
            ..State::default()
        };
        let selected = State {
            selection: true,
            ..one
        };
        for action in [
            Action::Copy,
            Action::AdjustSelection(Adjust::Left),
            Action::CopyUrl,
            Action::NextTab,
            Action::PreviousTab,
            Action::LastTab,
            Action::GotoTab(1),
            Action::MoveTab(1),
            Action::MoveTabToNewWindow,
        ] {
            assert!(!performable(action, one), "{action:?}");
        }
        assert!(performable(Action::Copy, selected));
        assert!(performable(
            Action::AdjustSelection(Adjust::EndOfLine),
            selected
        ));
        assert!(performable(Action::CopyUrl, State { link: true, ..one }));
        assert!(performable(Action::NextTab, three));
        assert!(performable(Action::MoveTabToNewWindow, three));
        // Already on the target tab: nothing to do.
        assert!(!performable(Action::LastTab, three));
        assert!(!performable(Action::GotoTab(3), three));
        assert!(!performable(Action::GotoTab(9), three));
        assert!(performable(Action::GotoTab(1), three));
        assert!(!performable(Action::MoveTab(3), three));
        assert!(performable(Action::MoveTab(-1), three));
        // Nothing to check: always.
        assert!(performable(Action::Paste, one));
        assert!(performable(Action::NewTab, one));
    }
    #[test]
    fn performable_search_actions() {
        let one = State {
            tabs: 1,
            ..State::default()
        };
        let selected = State {
            selection: true,
            ..one
        };
        // Search: Escape ends a search or closes an open bar, else reaches
        // the program; navigation needs a search, search_selection a selection.
        for action in [
            Action::EndSearch,
            Action::NavigateSearch(true),
            Action::SearchSelection,
        ] {
            assert!(!performable(action, one), "{action:?}");
        }
        let searching = State {
            search: true,
            ..one
        };
        assert!(performable(Action::EndSearch, searching));
        assert!(performable(Action::NavigateSearch(false), searching));
        assert!(performable(
            Action::EndSearch,
            State {
                find_bar: true,
                ..one
            }
        ));
        assert!(!performable(
            Action::NavigateSearch(true),
            State {
                find_bar: true,
                ..one
            }
        ));
        assert!(performable(Action::SearchSelection, selected));
        assert!(performable(Action::StartSearch, one));
    }
    #[test]
    fn window_focus_wraps() {
        assert_eq!(window_target(true, 2, 3), Some(0));
        assert_eq!(window_target(false, 0, 3), Some(2));
        assert_eq!(window_target(true, 0, 3), Some(1));
        assert_eq!(window_target(true, 0, 1), None);
        assert_eq!(window_target(false, 5, 3), None);
    }
    #[test]
    fn scroll_amounts() {
        assert_eq!(
            viewport(Action::ScrollPageUp, 24),
            Some(Viewport::Delta(-24))
        );
        assert_eq!(
            viewport(Action::ScrollPageDown, 24),
            Some(Viewport::Delta(24))
        );
        assert_eq!(
            viewport(Action::ScrollPageFractional(50), 25),
            Some(Viewport::Delta(12))
        );
        assert_eq!(
            viewport(Action::ScrollPageFractional(-150), 25),
            Some(Viewport::Delta(-37))
        );
        assert_eq!(
            viewport(Action::ScrollPageLines(-3), 25),
            Some(Viewport::Delta(-3))
        );
        assert_eq!(viewport(Action::ScrollToRow(7), 25), Some(Viewport::Row(7)));
        assert_eq!(
            viewport(Action::JumpToPrompt(-1), 25),
            Some(Viewport::Prompts(-1))
        );
        assert_eq!(viewport(Action::ScrollToTop, 25), Some(Viewport::Top));
        assert_eq!(viewport(Action::ScrollToBottom, 25), Some(Viewport::Bottom));
        assert_eq!(viewport(Action::SelectAll, 25), None);
    }
    #[test]
    fn crlf_for_text_files() {
        assert_eq!(windows_newlines(b"a\nb\r\nc\n"), b"a\r\nb\r\nc\r\n");
        assert_eq!(windows_newlines(b"\n\n"), b"\r\n\r\n");
        assert_eq!(windows_newlines(b""), b"");
        assert_eq!(
            windows_newlines(b"\x1b[31mred\x1b[0m"),
            b"\x1b[31mred\x1b[0m"
        );
    }
}
