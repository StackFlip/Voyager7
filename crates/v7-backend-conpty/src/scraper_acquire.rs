//! Native retained rows become chronological history only after a trusted credit epoch.
use alloc::vec::Vec;
use v7_backend_scraper::{Cell, Diff, Hints, Snapshot};
use v7_hook::legacy::{History, Layout, ROW_CREDIT};
pub(super) struct Frames {
    previous: Snapshot,
    next: Snapshot,
    history: Vec<Cell>,
}
impl Frames {
    pub(super) fn new(columns: u16, rows: u16) -> Result<Self, u32> {
        Ok(Self {
            previous: Snapshot::new(columns, rows).map_err(|_| 87_u32)?,
            next: Snapshot::new(columns, rows).map_err(|_| 87_u32)?,
            history: Vec::with_capacity(
                usize::from(columns) * usize::try_from(ROW_CREDIT).map_err(|_| 87_u32)?,
            ),
        })
    }
    pub(super) fn resize(&mut self, columns: u16, rows: u16) -> Result<(), u32> {
        if (self.previous.columns, self.previous.rows) != (columns, rows) {
            *self = Self::new(columns, rows)?;
        }
        Ok(())
    }
    pub(super) fn seed(&mut self, native: &Snapshot) -> Result<(), u32> {
        native.project(&mut self.previous).map_err(|_| 87_u32)
    }
    pub(super) fn emit<'a>(
        &mut self,
        diff: &'a mut Diff,
        old: &Snapshot,
        new: &Snapshot,
        layout: Option<Layout>,
        first: bool,
    ) -> Result<&'a [u8], u32> {
        new.project(&mut self.next).map_err(|_| 87_u32)?;
        self.history.clear();
        let mut scroll = 0;
        if let Some(layout) = layout
            && layout.advanced_rows() != 0
        {
            if first
                || layout.geometry() != (new.columns, new.rows)
                || old.columns != new.columns
                || old.rows != new.rows
                || layout.cursor() != (new.cursor.column, new.cursor.row)
                || (old.viewport.columns(), old.viewport.rows())
                    != (new.viewport.columns(), new.viewport.rows())
            {
                return Err(13);
            }
            let plan = History::new(
                old.viewport.top,
                new.viewport.top,
                new.viewport.rows(),
                layout,
            )
            .ok_or(13_u32)?;
            self.history(old, new, plan)?;
            scroll = -i32::from(plan.scroll_rows);
        }
        let bytes = diff
            .emit(
                (!first).then_some(&self.previous),
                &self.next,
                Hints {
                    dy: Some(scroll),
                    scrolled_out: (!self.history.is_empty()).then_some(self.history.as_slice()),
                    ..Hints::default()
                },
            )
            .map_err(|_| 87_u32)?;
        core::mem::swap(&mut self.previous, &mut self.next);
        Ok(bytes)
    }
    /// The agent needs visible cells for queries and native overlays, but only
    /// the UI owns user history. Avoid parsing the entire history twice.
    pub(super) fn emit_model<'a>(&self, diff: &'a mut Diff, first: bool) -> Result<&'a [u8], u32> {
        diff.emit(
            (!first).then_some(&self.next),
            &self.previous,
            Hints {
                dy: Some(0),
                ..Hints::default()
            },
        )
        .map_err(|_| 87_u32)
    }
    fn history(&mut self, old: &Snapshot, new: &Snapshot, plan: History) -> Result<(), u32> {
        let width = usize::from(new.viewport.columns());
        let count = usize::from(plan.scroll_rows) * width;
        if count > self.history.capacity() {
            return Err(87);
        }
        for row in 0..plan.old_prefix {
            self.history.extend_from_slice(old.row(row));
        }
        for row in plan.new_start..new.viewport.top {
            let start =
                usize::from(row) * usize::from(new.columns) + usize::from(new.viewport.left);
            self.history
                .extend_from_slice(new.cells.get(start..start + width).ok_or(87_u32)?);
        }
        assert_eq!(self.history.len(), count);
        Ok(())
    }
}

/// Keep an initially visible native cursor visible when the viewport shrinks.
pub(super) fn resized_top(
    top: u16,
    bottom: u16,
    cursor: u16,
    height: u16,
    buffer_rows: u16,
) -> u16 {
    let top = top.min(buffer_rows.saturating_sub(height));
    if cursor >= top && cursor <= bottom {
        top.max(cursor.saturating_add(1).saturating_sub(height))
    } else {
        top
    }
}
