use crate::{Attrs, Engine, GlyphRun};

/// Unconstrained font measurements in pixels at the requested size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    pub advance: f32,
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
}
impl Engine {
    /// Measure the face selected for the reference glyph H.
    /// # Errors
    /// Returns `None` if the selected face cannot be loaded.
    /// # Panics
    /// Panics for sizes outside the Engine's configured limits.
    pub fn font_metrics(&mut self, attrs: &Attrs<'_>, size_px: f32) -> Option<FontMetrics> {
        let mut run = GlyphRun::new(8);
        self.shape("H", attrs, size_px, &mut run);
        let glyph = run.glyphs().first()?;
        let font = self
            .fonts
            .get_font(glyph.font_id(), cosmic_text::fontdb::Weight::NORMAL)?;
        let metrics = font.as_swash().metrics(&[]).scale(size_px);
        Some(FontMetrics {
            advance: glyph.advance(),
            ascent: metrics.ascent,
            descent: metrics.descent.abs(),
            line_gap: metrics.leading.max(0.0),
        })
    }
}
