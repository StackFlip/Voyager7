use crate::{Attrs, Engine, GlyphRun};

/// Unconstrained font measurements in pixels at the requested size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontMetrics {
    pub advance: f32,
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    /// OS/2 cap height; zero when the font does not record one.
    pub cap_height: f32,
}

impl FontMetrics {
    /// These metrics as the face box a Nerd Font constraint aligns against.
    #[must_use]
    pub fn face(self) -> crate::nerd_font::FaceMetrics {
        crate::nerd_font::FaceMetrics {
            advance: f64::from(self.advance),
            ascent: f64::from(self.ascent),
            descent: f64::from(self.descent),
            line_gap: f64::from(self.line_gap),
            cap_height: (self.cap_height > 0.0).then_some(f64::from(self.cap_height)),
        }
    }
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
        let glyph = glyph.clone();
        let advance = self
            .varied_advance(&glyph, size_px)
            .unwrap_or_else(|| glyph.advance());
        Some(FontMetrics {
            advance,
            ascent: metrics.ascent,
            descent: metrics.descent.abs(),
            line_gap: metrics.leading.max(0.0),
            cap_height: metrics.cap_height.max(0.0),
        })
    }
}
