//! Native retained rows become chronological history only after a trusted credit epoch.
use alloc::{string::String, vec::Vec};
use v7_backend_scraper::{Cell, Diff, Hints, Snapshot, stream::Stream};
use v7_hook::legacy::{History, Layout, ROW_CREDIT};
/// What accounts for the rows that left the native viewport since the last frame.
#[derive(Clone, Copy, Debug)]
pub(super) enum Departed {
    /// A trusted credit epoch: its layout predicts them.
    Predicted(Layout),
    /// Nothing predicts them; the read covers rows still retained above the window.
    Retained,
    /// Streamed text already scrolled them through the frame and the UI.
    Replayed,
}
pub(super) struct Frames {
    previous: Snapshot,
    next: Snapshot,
    /// The agent's own model, which follows acquisitions only and keeps no history.
    shown: Snapshot,
    history: Vec<Cell>,
    stream: Option<Stream>,
    text: String,
    streamed_rows: u32,
}
impl Frames {
    pub(super) fn new(columns: u16, rows: u16) -> Result<Self, u32> {
        Ok(Self {
            previous: Snapshot::new(columns, rows).map_err(|_| 87_u32)?,
            next: Snapshot::new(columns, rows).map_err(|_| 87_u32)?,
            shown: Snapshot::new(columns, rows).map_err(|_| 87_u32)?,
            history: Vec::with_capacity(
                usize::from(columns) * usize::try_from(ROW_CREDIT).map_err(|_| 87_u32)?,
            ),
            stream: None,
            text: String::with_capacity(4 * TEXT_CHUNK),
            streamed_rows: 0,
        })
    }
    pub(super) fn resize(&mut self, columns: u16, rows: u16) -> Result<(), u32> {
        if (self.previous.columns, self.previous.rows) != (columns, rows) {
            *self = Self::new(columns, rows)?;
        }
        Ok(())
    }
    pub(super) fn seed(&mut self, native: &Snapshot) -> Result<(), u32> {
        self.stream = None;
        native.project(&mut self.previous).map_err(|_| 87_u32)?;
        self.shown.clone_from(&self.previous);
        Ok(())
    }
    /// The frame now equals the native viewport and its cursor lies inside it:
    /// text the hook publishes from here on is replayed onto it.
    pub(super) fn begin_stream(&mut self, attributes: u16, defaults: u16) {
        self.stream = Stream::new(&self.previous, attributes, defaults);
    }
    pub(super) fn end_stream(&mut self) {
        self.stream = None;
    }
    /// Replay published text. None means no stream is open: the caller drops the
    /// text and lets the next acquisition repaint the viewport from native cells.
    pub(super) fn replay(&mut self, text: &[u8]) -> Option<&str> {
        let stream = self.stream.as_mut()?;
        self.text.clear();
        stream
            .write(&mut self.previous, text, &mut self.text)
            .ok()?;
        self.streamed_rows = self.streamed_rows.saturating_add(stream.take_rows());
        Some(&self.text)
    }
    pub(super) fn take_streamed_rows(&mut self) -> u32 {
        core::mem::take(&mut self.streamed_rows)
    }
    pub(super) fn emit<'a>(
        &mut self,
        diff: &'a mut Diff,
        old: &Snapshot,
        new: &Snapshot,
        departed: Departed,
        first: bool,
    ) -> Result<&'a [u8], u32> {
        new.project(&mut self.next).map_err(|_| 87_u32)?;
        self.history.clear();
        let mut scroll = 0;
        if let Departed::Predicted(layout) = departed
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
        } else if !first
            && matches!(departed, Departed::Retained | Departed::Predicted(_))
            && let Some(rows) = v7_backend_scraper::acquisition::departed_rows(
                old,
                new,
                u16::try_from(ROW_CREDIT).map_err(|_| 87_u32)?,
            )
        {
            self.retained(new, rows)?;
            scroll = -i32::from(rows);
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
        self.stream = None;
        Ok(bytes)
    }
    /// The agent needs visible cells for queries and native overlays, but only
    /// the UI owns user history. Avoid parsing the entire history twice: the
    /// model moves from the frame it last showed straight to the current one.
    pub(super) fn emit_model<'a>(
        &mut self,
        diff: &'a mut Diff,
        first: bool,
    ) -> Result<&'a [u8], u32> {
        let bytes = diff
            .emit(
                (!first).then_some(&self.shown),
                &self.previous,
                Hints {
                    dy: Some(0),
                    ..Hints::default()
                },
            )
            .map_err(|_| 87_u32)?;
        self.shown.clone_from(&self.previous);
        Ok(bytes)
    }
    /// The `rows` buffer rows retained right above the new window, oldest first.
    fn retained(&mut self, new: &Snapshot, rows: u16) -> Result<(), u32> {
        let width = usize::from(new.viewport.columns());
        if usize::from(rows) * width > self.history.capacity() {
            return Err(87);
        }
        for row in new.viewport.top - rows..new.viewport.top {
            let start =
                usize::from(row) * usize::from(new.columns) + usize::from(new.viewport.left);
            self.history
                .extend_from_slice(new.cells.get(start..start + width).ok_or(87_u32)?);
        }
        Ok(())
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
///
/// A cursor on the window's last row stays there when the window grows too: the
/// UI terminal then pulls rows down out of its history (Ghostty does exactly when
/// its cursor is on the last row), so the window shows the rows conhost retains
/// above it. Growing into blank rows below instead, the next repaint from native
/// cells would overwrite the rows the UI pulled down and they would be lost.
pub(super) fn resized_top(
    top: u16,
    bottom: u16,
    cursor: u16,
    height: u16,
    buffer_rows: u16,
) -> u16 {
    if cursor == bottom && cursor >= top {
        return cursor
            .saturating_add(1)
            .saturating_sub(height)
            .min(buffer_rows.saturating_sub(height));
    }
    let top = top.min(buffer_rows.saturating_sub(height));
    if cursor >= top && cursor <= bottom {
        top.max(cursor.saturating_add(1).saturating_sub(height))
    } else {
        top
    }
}

/// Bytes moved from the shared ring per replay step.
pub(super) const TEXT_CHUNK: usize = 16384;
