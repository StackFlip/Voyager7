//! Ghostty's `font-variation`, `font-variation-bold`, `-italic` and
//! `-bold-italic`: variable-font axis values for each style. cosmic-text
//! only sets `wght` from the requested weight, so a glyph of a style with
//! variations is scaled here with swash directly, every configured axis
//! applied over that weight. Glyphs sit on the cell grid, so shaped
//! advances do not move them; the cell width is measured with the regular
//! style's axes ([`Engine::font_metrics`](crate::Engine::font_metrics)).
use crate::{Engine, Glyph};
use alloc::{boxed::Box, vec::Vec};
use cosmic_text::{CacheKey, CacheKeyFlags};
use swash::scale::{Render, ScaleContext, Source, StrikeWith, image::Image};
use swash::zeno::{Angle, Format, Transform};

/// One axis: its four-letter tag and value.
pub type Axis = ([u8; 4], f32);
/// At most this many axes per style; Ghostty's own list is unbounded, but
/// fonts define a handful.
pub const AXES_MAX: usize = 64;

/// The axes of each style, regular, bold, italic, bold italic, and the
/// rasters made with them.
pub(crate) struct Varied {
    styles: [Vec<Axis>; 4],
    context: ScaleContext,
    cache: Vec<(CacheKey, Option<Image>)>,
}
impl core::fmt::Debug for Varied {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Varied")
            .field("styles", &self.styles)
            .field("cached", &self.cache.len())
            .finish_non_exhaustive()
    }
}

/// The style index of a shaped glyph: bold from its weight, italic when
/// cosmic-text slants it or its face is italic.
fn style(engine: &Engine, glyph: &Glyph) -> usize {
    let bold = glyph.0.font_weight.0 >= 600;
    let italic = glyph.0.cache_key_flags.contains(CacheKeyFlags::FAKE_ITALIC)
        || engine
            .fonts
            .db()
            .face(glyph.font_id())
            .is_some_and(|face| face.style != cosmic_text::fontdb::Style::Normal);
    usize::from(bold) + 2 * usize::from(italic)
}

impl Engine {
    /// Set style `style`'s axes (0 regular, 1 bold, 2 italic, 3 bold
    /// italic); an empty list draws it as cosmic-text does.
    /// # Panics
    /// Panics on a style above 3 or more than [`AXES_MAX`] axes.
    pub fn set_variations(&mut self, style: usize, axes: &[Axis]) {
        assert!(style < 4);
        assert!(axes.len() <= AXES_MAX);
        let varied = self.varied.get_or_insert_with(|| {
            Box::new(Varied {
                styles: Default::default(),
                context: ScaleContext::new(),
                cache: Vec::new(),
            })
        });
        if let Some(slot) = varied.styles.get_mut(style) {
            slot.clear();
            slot.extend_from_slice(axes);
        }
        varied.cache.clear();
        if varied.styles.iter().all(Vec::is_empty) {
            self.varied = None;
        }
    }
    /// Take `other`'s drawing policies: raster hinting, the nostalgia bitmap
    /// strike, variation axes and turned-off styles. For an Engine rebuilt
    /// with other faces, which must draw as the one it replaces.
    pub fn copy_policies_from(&mut self, other: &Self) {
        self.raster_hinting = other.raster_hinting;
        self.bitmap_font.clone_from(&other.bitmap_font);
        self.styles_off = other.styles_off;
        self.varied = None;
        for style in 0..4 {
            let axes = other.variations(style);
            if !axes.is_empty() {
                self.set_variations(style, axes);
            }
        }
    }
    /// `font-style* = false`: draw style `style` (1 bold, 2 italic, 3 bold
    /// italic) in the regular style.
    pub fn set_style_off(&mut self, style: usize, off: bool) {
        if let Some(slot) = self.styles_off.get_mut(style).filter(|_| style > 0) {
            *slot = off;
        }
    }
    /// Whether `attrs` asks for a style that is turned off.
    pub(crate) fn style_off(&self, attrs: &cosmic_text::Attrs<'_>) -> bool {
        let bold = attrs.weight.0 >= 600;
        let italic = attrs.style != cosmic_text::fontdb::Style::Normal;
        let index = usize::from(bold) + 2 * usize::from(italic);
        index > 0 && self.styles_off.get(index).copied().unwrap_or(false)
    }
    /// The axes of style `style`, empty when none are set.
    #[must_use]
    pub fn variations(&self, style: usize) -> &[Axis] {
        self.varied
            .as_ref()
            .and_then(|v| v.styles.get(style))
            .map_or(&[], Vec::as_slice)
    }

    /// The configured axes of `font`'s variable font as swash settings: the
    /// glyph's weight on `wght` first, then each configured axis the font
    /// has whose value lies in its range (Ghostty ignores, not clamps, the
    /// rest).
    fn settings(font: &swash::FontRef<'_>, weight: f32, axes: &[Axis]) -> Vec<swash::Setting<f32>> {
        let variations = font.variations();
        let mut settings = Vec::with_capacity(axes.len() + 1);
        let wght = swash::Tag::from_be_bytes(*b"wght");
        if let Some(axis) = variations.find_by_tag(wght) {
            settings.push(swash::Setting {
                tag: wght,
                value: weight.clamp(axis.min_value(), axis.max_value()),
            });
        }
        for (tag, value) in axes {
            let tag = swash::Tag::from_be_bytes(*tag);
            if let Some(axis) = variations.find_by_tag(tag)
                && (axis.min_value()..=axis.max_value()).contains(value)
            {
                settings.retain(|s| s.tag != tag);
                settings.push(swash::Setting { tag, value: *value });
            }
        }
        settings
    }

    /// Rasterize `glyph` with its style's axes: Err when its style has
    /// none, so the caller uses cosmic-text's cache instead; Ok(None) when
    /// the glyph has no image. The image is borrowed from the cache.
    pub(crate) fn rasterize_varied(
        &mut self,
        glyph: &Glyph,
        key: CacheKey,
    ) -> Result<Option<&Image>, ()> {
        let style = style(self, glyph);
        let varied = self.varied.as_mut().ok_or(())?;
        let axes = varied
            .styles
            .get(style)
            .filter(|a| !a.is_empty())
            .ok_or(())?;
        if let Some(hit) = varied.cache.iter().position(|(k, _)| *k == key) {
            return Ok(varied.cache.get(hit).and_then(|(_, image)| image.as_ref()));
        }
        if varied.cache.len() >= self.limits.raster_entries as usize {
            varied.cache.clear();
        }
        let Some(font) = self.fonts.get_font(key.font_id, key.font_weight) else {
            return Ok(None);
        };
        let swash_font = font.as_swash();
        let settings = Self::settings(&swash_font, f32::from(key.font_weight.0), axes);
        let mut scaler = varied
            .context
            .builder(swash_font)
            .size(f32::from_bits(key.font_size_bits))
            .hint(!key.flags.contains(CacheKeyFlags::DISABLE_HINTING))
            .variations(settings.iter().copied())
            .build();
        let image = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ])
        .format(Format::Alpha)
        .transform(
            key.flags
                .contains(CacheKeyFlags::FAKE_ITALIC)
                .then(|| Transform::skew(Angle::from_degrees(14.0), Angle::from_degrees(0.0))),
        )
        .render(&mut scaler, key.glyph_id);
        varied.cache.push((key, image));
        Ok(varied.cache.last().and_then(|(_, image)| image.as_ref()))
    }

    /// The advance of `glyph_id` at `size_px` with the regular style's axes,
    /// or None without any.
    pub(crate) fn varied_advance(&mut self, glyph: &Glyph, size_px: f32) -> Option<f32> {
        let axes = self
            .varied
            .as_ref()?
            .styles
            .first()
            .filter(|a| !a.is_empty())?
            .clone();
        let font = self
            .fonts
            .get_font(glyph.font_id(), cosmic_text::fontdb::Weight::NORMAL)?;
        let swash_font = font.as_swash();
        let settings = Self::settings(&swash_font, 400.0, &axes);
        let coords: Vec<i16> = swash_font
            .variations()
            .normalized_coords(settings.iter().map(|s| (s.tag, s.value)))
            .collect();
        let metrics = swash_font.glyph_metrics(&coords).scale(size_px);
        Some(metrics.advance_width(glyph.glyph_id()))
    }
}
