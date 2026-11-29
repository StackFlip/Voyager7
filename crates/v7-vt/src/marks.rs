//! Where the shell's prompts are, for the scrollbar's marks, and what the
//! command typed at each one returned.
//!
//! Each prompt is a tracked grid reference: libghostty-vt moves it with its
//! row through scrolling, pruning, resize and reflow, and drops it when the
//! row is erased (`ghostty_tracked_grid_ref_has_value`). Nothing rescans
//! the scrollback; resolving the marks costs one lookup per prompt.
//!
//! The marks come from OSC 133. `A` starts a prompt. Not every route
//! carries `A`: the bundled `ConPTY` forwards only `C` and `D`, and inbox
//! `ConPTY` output loses `A` and `B` (`v7-backend-conpty`'s
//! `inbox_prompt_marks`). `D` ends a command where the next prompt
//! starts, so it places a provisional mark there, which an `A` on the
//! following line takes over. `D`'s exit code belongs to the prompt the
//! command was typed at.
use crate::{Error, Terminal, ffi};
use alloc::vec::Vec;
use core::{ffi::c_void, ptr};

/// The most prompts marked; the oldest goes first. Each one is a tracked
/// reference libghostty-vt updates on page operations, so they are capped.
pub const PROMPT_MARKS_MAX: usize = 1024;

/// What the command typed at a prompt returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// No command yet, or the shell sent no exit code.
    Unknown,
    Succeeded,
    Failed,
}

/// A prompt's screen row (`GHOSTTY_POINT_TAG_SCREEN`, the coordinates of
/// the scrollbar's `total`) and its command's outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromptRow {
    pub row: u64,
    pub outcome: Outcome,
}

#[derive(Debug)]
struct Mark {
    pin: *mut c_void,
    exit: Option<i32>,
    /// Placed by `D`; an `A` that follows takes it over.
    provisional: bool,
}

#[derive(Debug, Default)]
pub(crate) struct PromptMarks {
    marks: Vec<Mark>,
    serial: u64,
}
impl PromptMarks {
    /// Free every mark. `Terminal::drop` calls this before the terminal
    /// and its allocator go: a tracked reference frees through them.
    pub(crate) fn clear(&mut self) {
        for mark in self.marks.drain(..) {
            // SAFETY: Each handle is owned here and freed exactly once.
            unsafe { ghostty_tracked_grid_ref_free(mark.pin) };
        }
        self.serial += 1;
    }
    pub(crate) fn new() -> Self {
        Self {
            marks: Vec::with_capacity(PROMPT_MARKS_MAX),
            serial: 0,
        }
    }
    /// One OSC 133 step (`GhosttySemanticPromptKind`), from the
    /// synchronous callback: the terminal has applied it and holds no
    /// references, so it may be read and a reference tracked.
    pub(crate) fn event(
        &mut self,
        terminal: *mut c_void,
        kind: i32,
        primary: bool,
        exit: Option<i32>,
    ) {
        // Only the primary screen has the scrollback the marks are for.
        if active_screen(terminal) != Some(0) {
            return;
        }
        match kind {
            1 if primary => self.prompt(terminal, false),
            2 | 3 => {
                if let Some(last) = self.marks.last_mut() {
                    last.provisional = false;
                }
            }
            4 => {
                if let Some(last) = self.marks.last_mut()
                    && !last.provisional
                {
                    last.exit = exit;
                    self.serial += 1;
                }
                self.prompt(terminal, true);
            }
            _ => {}
        }
    }
    /// Mark the cursor's row, unless the newest mark is already there; a
    /// provisional mark moves to it instead.
    fn prompt(&mut self, terminal: *mut c_void, provisional: bool) {
        let Some((point, row)) = cursor_row(terminal) else {
            return;
        };
        if let Some(last) = self.marks.last_mut() {
            if screen_row(last.pin) == Some(row) {
                last.provisional &= provisional;
                return;
            }
            if last.provisional {
                // SAFETY: The handle is owned and belongs to this terminal.
                if unsafe { ghostty_tracked_grid_ref_set(last.pin, terminal, point) } == 0 {
                    last.provisional = provisional;
                    self.serial += 1;
                }
                return;
            }
        }
        let mut pin = ptr::null_mut();
        // SAFETY: A point in the active area; the handle is owned on success.
        if unsafe { ghostty_terminal_grid_ref_track(terminal, point, &raw mut pin) } != 0
            || pin.is_null()
        {
            return;
        }
        if self.marks.len() == PROMPT_MARKS_MAX {
            let oldest = self.marks.remove(0);
            // SAFETY: Owned, removed from the list, freed once.
            unsafe { ghostty_tracked_grid_ref_free(oldest.pin) };
        }
        assert!(self.marks.len() < PROMPT_MARKS_MAX);
        self.marks.push(Mark {
            pin,
            exit: None,
            provisional,
        });
        self.serial += 1;
    }
}

fn active_screen(terminal: *mut c_void) -> Option<u32> {
    let mut screen = 0_u32;
    // SAFETY: Data key 6 (ACTIVE_SCREEN) fills a u32-sized enum.
    let result =
        unsafe { ffi::ghostty_terminal_get(terminal, 6, ptr::from_mut(&mut screen).cast()) };
    (result == 0).then_some(screen)
}

/// The cursor row's first cell as an active-area point, and its screen row.
fn cursor_row(terminal: *mut c_void) -> Option<(ffi::Point, u64)> {
    let mut y = 0_u16;
    // SAFETY: Data key 4 (CURSOR_Y) fills a u16.
    if unsafe { ffi::ghostty_terminal_get(terminal, 4, ptr::from_mut(&mut y).cast()) } != 0 {
        return None;
    }
    let point = ffi::Point {
        tag: 0,
        value: ffi::Coordinate {
            coordinate: ffi::Position {
                x: 0,
                y: u32::from(y),
            },
        },
    };
    let mut reference = ffi::GridRef {
        size: size_of::<ffi::GridRef>(),
        ..ffi::GridRef::default()
    };
    let mut screen = ffi::Position { x: 0, y: 0 };
    // SAFETY: A fresh ref, converted before anything changes the terminal.
    unsafe {
        if ffi::ghostty_terminal_grid_ref(terminal, point, &raw mut reference) != 0
            || crate::selection::point_from_grid_ref(
                terminal,
                &raw const reference,
                2,
                &raw mut screen,
            ) != 0
        {
            return None;
        }
    }
    Some((point, u64::from(screen.y)))
}

fn screen_row(pin: *mut c_void) -> Option<u64> {
    let mut point = ffi::Position { x: 0, y: 0 };
    // SAFETY: An owned handle; tag 2 is screen coordinates.
    let result = unsafe { ghostty_tracked_grid_ref_point(pin, 2, &raw mut point) };
    (result == 0).then_some(u64::from(point.y))
}

impl Terminal {
    /// Changes whenever a prompt mark is added, moved or given an outcome
    /// (not when libghostty-vt moves one with its row).
    #[must_use]
    pub fn prompt_serial(&self) -> u64 {
        self.replies.prompts.serial
    }
    /// The prompts still on screen, oldest first, into `out` (cleared).
    /// Marks whose rows were erased are forgotten.
    /// # Panics
    /// Never: the marks are capped at [`PROMPT_MARKS_MAX`].
    pub fn prompt_rows(&mut self, out: &mut Vec<PromptRow>) {
        out.clear();
        let marks = &mut self.replies.prompts.marks;
        let before = marks.len();
        marks.retain(|mark| {
            let Some(row) = screen_row(mark.pin) else {
                // SAFETY: Owned, leaving the list, freed once.
                unsafe { ghostty_tracked_grid_ref_free(mark.pin) };
                return false;
            };
            out.push(PromptRow {
                row,
                outcome: match mark.exit {
                    None => Outcome::Unknown,
                    Some(0) => Outcome::Succeeded,
                    Some(_) => Outcome::Failed,
                },
            });
            true
        });
        if marks.len() != before {
            self.replies.prompts.serial += 1;
        }
        assert!(out.len() <= PROMPT_MARKS_MAX);
    }
    /// Scroll the viewport's top to the `prompts`th prompt mark above it
    /// (negative) or below it. False without one there. This is
    /// `jump_to_prompt` for routes that lose `OSC 133;A`, where
    /// libghostty-vt has no prompt rows to jump between.
    pub fn jump_to_mark(&mut self, prompts: i64) -> bool {
        let Ok(top) = self.scrollbar().map(|s| s.offset) else {
            return false;
        };
        let Ok(count) = usize::try_from(prompts.unsigned_abs()) else {
            return false;
        };
        let marks = &self.replies.prompts.marks;
        let row = |mark: &Mark| screen_row(mark.pin);
        let nth = count.checked_sub(1);
        // Marks are oldest first, so in screen order.
        let target = nth.and_then(|nth| {
            if prompts < 0 {
                marks
                    .iter()
                    .rev()
                    .filter_map(row)
                    .filter(|r| *r < top)
                    .nth(nth)
            } else {
                marks.iter().filter_map(row).filter(|r| *r > top).nth(nth)
            }
        });
        let Some(target) = target else {
            return false;
        };
        self.scroll_to(crate::viewport::Scroll::Row(target));
        true
    }
    /// The scrollbar's state (`GHOSTTY_TERMINAL_DATA_SCROLLBAR`): total
    /// rows, the viewport's top row and its height.
    /// # Errors
    /// Returns a terminal query error.
    pub fn scrollbar(&self) -> Result<v7_core::scrollbar::State, Error> {
        let mut raw = [0_u64; 3];
        // SAFETY: Data key 9 fills a GhosttyTerminalScrollbar, three u64s.
        unsafe { self.get(9, &mut raw) }?;
        let [total, offset, len] = raw;
        Ok(v7_core::scrollbar::State { total, offset, len })
    }
    /// The selection's first and last screen rows, top first.
    /// # Errors
    /// Returns a terminal query error.
    pub fn selection_rows(&self) -> Result<Option<(u64, u64)>, Error> {
        Ok(self.selection_points()?.map(|(start, end)| {
            let (a, b) = (u64::from(start.y), u64::from(end.y));
            (a.min(b), a.max(b))
        }))
    }
}

unsafe extern "C" {
    fn ghostty_terminal_grid_ref_track(
        terminal: *mut c_void,
        point: ffi::Point,
        reference: *mut *mut c_void,
    ) -> i32;
    fn ghostty_tracked_grid_ref_set(
        reference: *mut c_void,
        terminal: *mut c_void,
        point: ffi::Point,
    ) -> i32;
    fn ghostty_tracked_grid_ref_point(
        reference: *mut c_void,
        tag: u32,
        point: *mut ffi::Position,
    ) -> i32;
    fn ghostty_tracked_grid_ref_free(reference: *mut c_void);
}
