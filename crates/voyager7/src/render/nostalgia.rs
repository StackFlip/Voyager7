//! `v7-nostalgia` in the renderer: bitmap-font cells on an integer pixel grid.
//!
//! The policy (who draws a cell, how fallback glyphs are thresholded, the scale
//! step) lives in `v7_text::nostalgia`, where the CPU goldens test it; this
//! module only places its masks in the atlas and on the grid.
use super::Frame;
use alloc::sync::Arc;
use v7_core::{Cell, Column, Geometry, LogicalPx, Row};
use v7_text::nostalgia::{self, BitmapFont, CellSource, PixelGrid};

/// UV marker for a bitmap glyph with no lit pixel (a space): claimed, never drawn.
const BLANK: [f32; 4] = [-1.0; 4];

/// Cell metrics in logical pixels for `font` at the scale step of `size`
/// (pixels at 96 DPI, as `font-size * 4 / 3`) on a `dpi` display: the
/// geometry then snaps them to exactly `width*k` by `height*k` device pixels.
pub(super) fn metrics(font: &BitmapFont, size: f32, dpi: u16) -> v7_core::FontMetrics {
    let dpi = dpi.max(1);
    let scale = nostalgia::scale(size * 0.75, u32::from(dpi));
    let unit = f64::from(scale) * 96.0 / f64::from(dpi);
    v7_core::FontMetrics {
        advance: LogicalPx(f64::from(font.width()) * unit),
        ascent: LogicalPx(f64::from(font.ascent()) * unit),
        descent: LogicalPx(f64::from(font.height() - font.ascent()) * unit),
        line_gap: LogicalPx(0.0),
        // Underline on the bottom row, strikethrough through the x-height, both
        // one font pixel thick.
        underline_offset: LogicalPx(unit),
        strikethrough_offset: LogicalPx(-3.0 * unit),
        decoration_thickness: LogicalPx(unit),
    }
}

/// The bitmap strike and scale a Frame draws with, from the Engine and the
/// geometry built for it.
pub(super) fn frame_font(
    engine: &v7_text::Engine,
    geometry: Geometry,
) -> Option<(Arc<BitmapFont>, u16)> {
    let font = engine.bitmap_font_shared()?;
    let height = i32::from(font.height());
    let scale = u16::try_from(geometry.cell_height_px().0 / height).ok()?;
    (scale >= 1).then_some((font, scale))
}

impl Frame {
    /// The scale step, or 1 outside nostalgia mode.
    pub(super) fn pixel_scale(&self) -> u16 {
        self.nostalgia.as_ref().map_or(1, |(_, scale)| *scale)
    }

    /// Who draws `source` in nostalgia mode; `None` outside it.
    fn source(&self, source: &crate::screen::Cell, sprites: bool, rtl: bool) -> Option<CellSource> {
        let (font, _) = self.nostalgia.as_ref()?;
        if source.text.is_empty() {
            return Some(CellSource::Bitmap(' '));
        }
        Some(font.cell_source(&source.text, sprites, rtl))
    }

    /// Whether `source` is drawn as a whole cell (bitmap glyph or sprite)
    /// rather than shaped.
    pub(super) fn claims(&self, source: &crate::screen::Cell, sprites: bool) -> bool {
        match self.source(source, sprites, false) {
            Some(source) => source != CellSource::Text,
            None => sprites && source.text.chars().next().is_some_and(super::is_sprite),
        }
    }

    /// Draw `source` as a whole cell at visual `(column, row)` if it is a bitmap
    /// glyph or a sprite; false leaves it to shaping.
    pub(super) fn whole_cell(
        &mut self,
        source: &crate::screen::Cell,
        (column, row): (u16, u16),
        geometry: Geometry,
        (sprites, rtl): (bool, bool),
    ) -> Result<bool, ()> {
        match self.source(source, sprites, rtl) {
            None if sprites => self.sprite(source, column, row, geometry),
            None | Some(CellSource::Text) => Ok(false),
            Some(CellSource::Sprite(character)) => {
                self.draw_sprite(character, source.foreground, (column, row), geometry)
            }
            Some(CellSource::Bitmap(character)) => {
                let uv = self.bitmap_uv(character)?;
                if uv != BLANK {
                    let rect = geometry.cell_rect(Cell {
                        column: Column(column),
                        row: Row(row),
                    });
                    self.solid_rect(rect, uv, source.foreground);
                }
                Ok(true)
            }
        }
    }

    /// Atlas UV of a bitmap glyph enlarged to the cell, or [`BLANK`].
    fn bitmap_uv(&mut self, character: char) -> Result<[f32; 4], ()> {
        if let Some((_, uv)) = self.sprite_uv.iter().find(|(c, _)| *c == character) {
            return Ok(*uv);
        }
        let (font, scale) = self.nostalgia.clone().ok_or(())?;
        let width = u32::from(font.width() * scale);
        let height = u32::from(font.height() * scale);
        let mut mask = core::mem::take(&mut self.sprite_mask);
        let data = mask.get_mut(..(width * height) as usize).ok_or(())?;
        font.render(character, scale, data);
        let uv = if data.contains(&255) {
            self.insert_data(width, height, data, false)?
        } else {
            BLANK
        };
        self.sprite_mask = mask;
        self.sprite_uv.push((character, uv));
        Ok(uv)
    }

    /// A sprite on the bitmap font's base grid, enlarged to the cell.
    pub(super) fn base_grid_sprite(&mut self, character: char) -> Result<Option<[f32; 4]>, ()> {
        let Some((font, scale)) = self.nostalgia.clone() else {
            return Ok(None);
        };
        let base = (font.width(), font.height());
        let size = usize::from(base.0 * scale) * usize::from(base.1 * scale);
        let scratch = usize::from(base.0) * usize::from(base.1) * 2;
        let mut mask = core::mem::take(&mut self.sprite_mask);
        if mask.len() < size + scratch {
            mask.resize(size + scratch, 0);
        }
        let (data, spare) = mask.split_at_mut_checked(size).ok_or(())?;
        nostalgia::sprite(character, base, scale, spare, data);
        let uv = self.insert_data(
            u32::from(base.0 * scale),
            u32::from(base.1 * scale),
            data,
            false,
        )?;
        self.sprite_mask = mask;
        Ok(Some(uv))
    }

    /// The pixel policy for a shaped cluster, in nostalgia mode.
    pub(super) fn grid_policy(&self, cluster: &str) -> Option<PixelGrid> {
        let (font, scale) = self.nostalgia.as_ref()?;
        Some(PixelGrid::for_cluster(font, *scale, cluster))
    }
}

/// A shaped glyph's pen offset in device pixels, snapped to whole logical
/// pixels when it is drawn on the logical grid.
pub(super) fn offset(value: f32, policy: Option<PixelGrid>) -> i32 {
    let value = super::round_pixel(value);
    match policy {
        Some(grid) if !grid.device => nostalgia::snap(value, grid.scale),
        _ => value,
    }
}
