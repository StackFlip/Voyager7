//! Nerd Font icons in the renderer: Ghostty's per-code-point constraints
//! (`v7_text::nerd_font`) and its two-cell allowance before a blank cell.
//!
//! Each Frame derives the grid metrics once from the primary face at the
//! shaping size; each rebuilt row records how many cells every icon may use.
use super::Frame;
use v7_core::{Cell, Column, Geometry, Row};
use v7_text::nerd_font::{GridMetrics, constraint_width, render_constraint};
use v7_text::{Attrs, Engine};

/// The first code point of a cell, or 0 for an empty one.
fn first(cell: &crate::screen::Cell) -> u32 {
    cell.text.chars().next().map_or(0, u32::from)
}

/// The grid a constraint aligns icons in: the primary face measured at the
/// shaping `size`, the snapped cell and its baseline.
pub(super) fn metrics(
    engine: &mut Engine,
    attrs: &Attrs<'_>,
    size: f32,
    geometry: Geometry,
) -> Option<GridMetrics> {
    let face = engine.font_metrics(attrs, size)?;
    let cell = Cell {
        column: Column(0),
        row: Row(0),
    };
    let top = geometry.cell_rect(cell).top.0;
    let baseline = geometry.glyph_baseline(cell).y.0 - top;
    let width = u32::try_from(geometry.cell_width_px().0).ok()?;
    let height = geometry.cell_height_px().0;
    Some(GridMetrics::new(
        face.face(),
        (width, u32::try_from(height).ok()?),
        f64::from(height - baseline),
    ))
}

impl Frame {
    /// Record, per column of `row`, how many cells its icon may use (0 for a
    /// cell drawn without a constraint).
    pub(super) fn icon_widths(
        &mut self,
        screen: &crate::screen::Screen,
        row: u16,
    ) -> Result<(), ()> {
        let cells = screen
            .cells
            .chunks_exact(usize::from(screen.cols))
            .nth(usize::from(row))
            .ok_or(())?;
        self.icon_widths.clear();
        let enabled = self.icon_metrics.is_some();
        for (column, cell) in cells.iter().enumerate() {
            let cp = first(cell);
            let width = if enabled && render_constraint(cp).is_some() {
                constraint_width(
                    column.checked_sub(1).and_then(|c| cells.get(c)).map(first),
                    cp,
                    if cell.wide == 1 { 2 } else { 1 },
                    cells.get(column + 1).map(first),
                )
            } else {
                0
            };
            self.icon_widths.push(width);
        }
        Ok(())
    }

    /// The constraint key for a glyph of `cluster` in logical `column`:
    /// its code point and the cells it may use, at most `limit`.
    pub(super) fn icon(&self, cluster: &str, column: u16, limit: u8) -> Option<(u32, u8)> {
        self.icon_metrics?;
        let cp = cluster.chars().next().map(u32::from)?;
        let width = *self.icon_widths.get(usize::from(column))?;
        (width > 0).then_some((cp, width.min(limit)))
    }
}
