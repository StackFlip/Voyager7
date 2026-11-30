//! Mark mode on the active surface (`v7_toggle_mark_mode`,
//! `v7_core::mark_mode`): a keyboard selection that starts at the cursor.
use super::{Presentation, platform};
use alloc::{format, string::String};
use v7_core::mark_mode::{Mark, Step};

impl Presentation {
    /// `v7_toggle_mark_mode` or a mark-mode key.
    pub(super) fn mark_action(
        &mut self,
        action: v7_core::bindings::Action,
        window: &platform::Window,
        terminal: &mut v7_vt::Terminal,
        mouse: &mut crate::mouse::Input,
    ) -> Result<(), String> {
        match action {
            v7_core::bindings::Action::Mark(mark) => self.mark(mark, window, terminal, mouse),
            _ => self.toggle_mark_mode(terminal, mouse),
        }
    }
    /// `v7_toggle_mark_mode`: enter mark mode at the cursor (or with the
    /// selection already there), or leave it and clear the selection.
    fn toggle_mark_mode(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        mouse: &mut crate::mouse::Input,
    ) -> Result<(), String> {
        if mouse.selection.mark {
            terminal
                .select(None, self.screen.cols)
                .map_err(|e| format!("mark mode failed: {e:?}"))?;
            mouse.selection.clear();
        } else {
            if !terminal.has_selection() {
                // The cursor's cell, or the viewport's first when the view is
                // scrolled away from it.
                let cursor = self.screen.cursor;
                let index = if cursor.positioned
                    && cursor.column < self.screen.cols
                    && cursor.row < self.screen.rows
                {
                    u32::from(cursor.row) * u32::from(self.screen.cols) + u32::from(cursor.column)
                } else {
                    0
                };
                terminal
                    .select(Some((index, index)), self.screen.cols)
                    .map_err(|e| format!("mark mode failed: {e:?}"))?;
            }
            mouse.selection.mark = true;
        }
        self.show_mark(terminal, mouse)
    }
    /// A mark-mode key (`v7_core::mark_mode::key`).
    fn mark(
        &mut self,
        mark: Mark,
        window: &platform::Window,
        terminal: &mut v7_vt::Terminal,
        mouse: &mut crate::mouse::Input,
    ) -> Result<(), String> {
        let failed = |e: v7_vt::Error| format!("mark mode failed: {e:?}");
        let Some([anchor, end]) = terminal.selection_ends().map_err(failed)? else {
            mouse.selection.mark = false;
            return self.show_mark(terminal, mouse);
        };
        match mark {
            Mark::Copy | Mark::Cancel => {
                if mark == Mark::Copy {
                    mouse.copy(window, terminal, false);
                }
                terminal.select(None, self.screen.cols).map_err(failed)?;
                mouse.selection.clear();
            }
            Mark::Move(Step::Adjust(adjust)) => {
                // Arrows move one cell; the rest as `adjust_selection`.
                let cols = self.screen.cols;
                let target = match adjust {
                    v7_core::bindings::Adjust::Left if end.0 > 0 => Some((end.0 - 1, end.1)),
                    v7_core::bindings::Adjust::Left if end.1 > 0 => Some((cols - 1, end.1 - 1)),
                    v7_core::bindings::Adjust::Right if end.0 + 1 < cols => {
                        Some((end.0 + 1, end.1))
                    }
                    _ => None,
                };
                let target = if let Some(target) = target {
                    target
                } else {
                    terminal.select_screen(end, end, false).map_err(failed)?;
                    terminal.adjust_selection(adjust).map_err(failed)?;
                    terminal
                        .selection_ends()
                        .map_err(failed)?
                        .map_or(end, |[_, e]| e)
                };
                terminal
                    .select_screen(target, target, false)
                    .map_err(failed)?;
            }
            Mark::Extend(Step::Adjust(adjust), rectangle) => {
                terminal
                    .select_screen(anchor, end, rectangle)
                    .map_err(failed)?;
                terminal.adjust_selection(adjust).map_err(failed)?;
            }
            Mark::Move(step) | Mark::Extend(step, _) => {
                let top = terminal.viewport_top().map_err(failed)?;
                let cols = u32::from(self.screen.cols);
                let row = end.1.saturating_sub(top);
                let index = row * cols + u32::from(end.0);
                let next = crate::selection::Selection::word_step(
                    &self.screen,
                    index,
                    step == Step::WordRight,
                    &mouse.settings.boundaries,
                );
                let target = (
                    u16::try_from(next % cols).map_err(|_| String::from("mark mode failed"))?,
                    top + next / cols,
                );
                let (start, rectangle) = match mark {
                    Mark::Extend(_, rectangle) => (anchor, rectangle),
                    _ => (target, false),
                };
                terminal
                    .select_screen(start, target, rectangle)
                    .map_err(failed)?;
            }
        }
        self.show_mark(terminal, mouse)
    }
    /// Redraw the selection and the mark box after a mark-mode change.
    fn show_mark(
        &mut self,
        terminal: &v7_vt::Terminal,
        mouse: &mut crate::mouse::Input,
    ) -> Result<(), String> {
        mouse
            .refresh(terminal, &self.screen)
            .map_err(|()| String::from("selection refresh failed"))?;
        self.frame.selection = mouse.selection;
        self.frame.selection_dirty = true;
        Ok(())
    }
}
