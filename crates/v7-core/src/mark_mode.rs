//! Mark mode: selecting with the keyboard (`v7_toggle_mark_mode`, Windows
//! Terminal's `markMode`, Ctrl+Shift+M by default). Ghostty has
//! `adjust_selection` but no way to start a selection from the keyboard.
//!
//! While a surface is in mark mode these keys act before any key binding;
//! every other key keeps its binding, and one that reaches the program
//! ends mark mode.
//!
//! | Keys | Mark mode |
//! | --- | --- |
//! | Arrows, Home, End, PgUp, PgDn | move the mark (a one-cell selection) |
//! | Shift + those | extend the selection (Ghostty's `adjust_selection`) |
//! | Ctrl+Left/Right (with Shift: extend) | to the previous or next word |
//! | Ctrl+Home/End (with Shift: extend) | to the top-left or bottom-right of the screen |
//! | Alt with any extend key | extend as a block (rectangle) |
//! | Enter | copy (`copy_to_clipboard`), leave mark mode, clear the selection |
//! | Esc | leave mark mode and clear the selection |
use crate::bindings::{Action, Adjust};
use crate::input::{self, Event, Key};

/// Where a mark-mode key moves the selection's end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// One cell or row, Home/End, a page: as `adjust_selection`.
    Adjust(Adjust),
    /// The start of the previous word.
    WordLeft,
    /// The start of the next word.
    WordRight,
}
/// A mark-mode key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Move the mark: the selection becomes the one cell at the new place.
    Move(Step),
    /// Move the selection's end; true extends as a block.
    Extend(Step, bool),
    Copy,
    Cancel,
}
const SHIFT: u16 = 1;
const CTRL: u16 = 2;
const ALT: u16 = 4;
const SUPER: u16 = 8;

/// The mark-mode meaning of a key press or repeat, or None to leave the
/// key to the bindings and the program.
#[must_use]
pub fn key(event: Event<'_>) -> Option<Action> {
    if event.action == input::Action::Release || event.mods & SUPER != 0 {
        return None;
    }
    let ctrl = event.mods & CTRL != 0;
    let step = match event.key {
        Key::ENTER | Key::NUMPAD_ENTER if event.mods & (CTRL | ALT) == 0 => {
            return Some(Action::Mark(Mark::Copy));
        }
        Key::ESCAPE if event.mods == 0 => return Some(Action::Mark(Mark::Cancel)),
        Key::ARROW_LEFT if ctrl => Step::WordLeft,
        Key::ARROW_RIGHT if ctrl => Step::WordRight,
        Key::ARROW_LEFT => Step::Adjust(Adjust::Left),
        Key::ARROW_RIGHT => Step::Adjust(Adjust::Right),
        Key::ARROW_UP if !ctrl => Step::Adjust(Adjust::Up),
        Key::ARROW_DOWN if !ctrl => Step::Adjust(Adjust::Down),
        Key::HOME if ctrl => Step::Adjust(Adjust::Home),
        Key::END if ctrl => Step::Adjust(Adjust::End),
        Key::HOME => Step::Adjust(Adjust::BeginningOfLine),
        Key::END => Step::Adjust(Adjust::EndOfLine),
        Key::PAGE_UP if !ctrl => Step::Adjust(Adjust::PageUp),
        Key::PAGE_DOWN if !ctrl => Step::Adjust(Adjust::PageDown),
        _ => return None,
    };
    Some(Action::Mark(if event.mods & SHIFT != 0 {
        Mark::Extend(step, event.mods & ALT != 0)
    } else {
        Mark::Move(step)
    }))
}
