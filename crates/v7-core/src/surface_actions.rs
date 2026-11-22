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
