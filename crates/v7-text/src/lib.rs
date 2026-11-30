//! CPU Text Engine over caller-supplied fonts. No filesystem or platform services.
//!
//! Sizes and advances are pixels. Shape one paragraph at a time; output is ordered
//! from left to right on screen, with byte ranges into the original UTF-8 input.
//! cosmic-text owns internal scratch allocations; see the allocation integration test.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
pub use cosmic_text::{Attrs, Family, FeatureTag, FontFeatures, fontdb};
use cosmic_text::{Buffer, FontSystem, Hinting, LayoutGlyph, Metrics, Shaping, SwashCache, Wrap};
pub use unicode_segmentation::UnicodeSegmentation;

pub mod alias;
pub mod bidi;
mod bitmap;
pub mod compose;
pub mod discovery;
mod emoji_data;
mod joining;
pub mod metrics;
pub mod nerd_font;
pub mod nostalgia;
mod reconfigure;
mod simple;
pub mod sprite;
pub mod variation;
pub use bitmap::{Bitmap, BitmapFormat};

/// Resource caps. Defaults accommodate a long terminal row and 256px glyphs.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Faces, counting each face of a collection, from any source.
    pub font_count: u32,
    /// Bytes `Engine::new` copies. Shared sources (`from_shared`, `add_font`)
    /// are not copied and do not count.
    pub font_bytes: u32,
    pub text_bytes: u32,
    pub raster_entries: u32,
    pub size_px: u16,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            font_count: 32,
            font_bytes: 32 * 1024 * 1024,
            text_bytes: 16 * 1024,
            raster_entries: 1024,
            size_px: 256,
        }
    }
}

/// Font data rejected during construction (font count includes collection faces).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FontError {
    InvalidFont,
    FontLimit,
    ByteLimit,
}

/// The embedding direction of a glyph, independent of visual output order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    LeftToRight,
    RightToLeft,
}

/// A shaped glyph tied to the Engine that produced it. Offsets use pixels.
#[derive(Clone, Debug)]
pub struct Glyph(LayoutGlyph);

impl Glyph {
    #[must_use]
    pub const fn glyph_id(&self) -> u16 {
        self.0.glyph_id
    }
    #[must_use]
    pub const fn font_id(&self) -> fontdb::ID {
        self.0.font_id
    }
    #[must_use]
    pub fn cluster(&self) -> core::ops::Range<u32> {
        // The engine bounds every line to u32 bytes before shaping.
        u32::try_from(self.0.start).unwrap_or(u32::MAX)
            ..u32::try_from(self.0.end).unwrap_or(u32::MAX)
    }
    #[must_use]
    pub const fn advance(&self) -> f32 {
        self.0.w
    }
    #[must_use]
    pub const fn x(&self) -> f32 {
        self.0.x
    }
    /// The weight it was shaped with (400 regular, 700 bold).
    #[must_use]
    pub const fn weight(&self) -> u16 {
        self.0.font_weight.0
    }
    #[must_use]
    pub fn offset(&self) -> (f32, f32) {
        (
            self.0.x_offset * self.0.font_size,
            self.0.y_offset * self.0.font_size,
        )
    }
    /// This glyph's font, size and attributes drawing `glyph_id` at `x` instead.
    pub(crate) fn substitute(&self, glyph_id: u16, x: f32, advance: f32) -> Self {
        let mut glyph = self.0.clone();
        glyph.glyph_id = glyph_id;
        glyph.x = x;
        glyph.w = advance;
        glyph.x_offset = 0.0;
        glyph.y_offset = 0.0;
        Self(glyph)
    }
    #[must_use]
    pub fn direction(&self) -> Direction {
        if self.0.level.is_rtl() {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        }
    }
}

/// Reusable output storage; its explicit cap never grows during shaping.
#[derive(Debug)]
pub struct GlyphRun {
    glyphs: Vec<Glyph>,
    limit: u32,
    missing: Vec<core::ops::Range<u32>>,
}

impl GlyphRun {
    /// # Panics
    /// Panics if the cap is zero.
    #[must_use]
    pub fn new(glyph_count: u32) -> Self {
        assert!(glyph_count > 0);
        Self {
            glyphs: Vec::with_capacity(glyph_count as usize),
            limit: glyph_count,
            missing: Vec::with_capacity(glyph_count as usize),
        }
    }
    #[must_use]
    pub fn missing_clusters(&self) -> &[core::ops::Range<u32>] {
        &self.missing
    }
    #[must_use]
    pub fn glyphs(&self) -> &[Glyph] {
        &self.glyphs
    }
}

/// Raster policy, independent of disabled layout hinting.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RasterHinting {
    #[default]
    Enabled,
    Disabled,
}

/// Text Engine with no font discovery. Font bytes are copied only at construction.
#[derive(Debug)]
pub struct Engine {
    fonts: FontSystem,
    buffer: Buffer,
    cache: SwashCache,
    limits: Limits,
    font_bytes: usize,
    cluster_families: Vec<(String, String)>,
    raster_hinting: RasterHinting,
    bitmap_font: Option<alloc::sync::Arc<nostalgia::BitmapFont>>,
    grid_scratch: Vec<u8>,
    simple: Option<simple::SimpleText>,
    scale: nerd_font::Scale,
    /// `font-variation*` axes and their rasters; None without any.
    varied: Option<alloc::boxed::Box<variation::Varied>>,
    /// `font-style* = false`: bold, italic and bold italic text that draws
    /// in the regular style instead (index 0 is never off).
    styles_off: [bool; 4],
}

impl Engine {
    /// Resolve the font recorded on an actual shaped glyph.
    #[must_use]
    pub fn face_name(&self, glyph: &Glyph) -> String {
        self.fonts
            .db()
            .face(glyph.font_id())
            .map_or_else(String::new, |face| face.post_script_name.clone())
    }

    /// # Errors
    /// Returns an error for invalid fonts or data exceeding the configured caps.
    /// # Panics
    /// Panics for zero caps.
    pub fn new(fonts: &[&[u8]], limits: Limits) -> Result<Self, FontError> {
        assert!(limits.font_count > 0);
        assert!(limits.font_bytes > 0);
        assert!(limits.text_bytes > 0);
        assert!(limits.raster_entries > 0);
        assert!(limits.size_px > 0);
        let db = load_fonts(fonts, limits)?;
        let fonts_bytes = fonts.iter().map(|b| b.len()).sum();
        let mut fonts = FontSystem::new_with_locale_and_db("en-US".into(), db);
        let mut buffer = Buffer::new(&mut fonts, Metrics::new(16.0, 20.0));
        buffer.set_wrap(Wrap::None);
        buffer.set_hinting(Hinting::Disabled);
        Ok(Self {
            fonts,
            buffer,
            cache: SwashCache::new(),
            limits,
            font_bytes: fonts_bytes,
            cluster_families: Vec::new(),
            raster_hinting: RasterHinting::default(),
            bitmap_font: None,
            grid_scratch: Vec::new(),
            simple: None,
            scale: nerd_font::Scale::new(),
            varied: None,
            styles_off: [false; 4],
        })
    }

    /// The kashida (U+0640 ARABIC TATWEEL) in `glyph`'s font: glyph id and advance
    /// in pixels at `glyph`'s size, or `None` when the font has no kashida.
    pub(crate) fn kashida(&self, glyph: &Glyph) -> Option<(u16, f32)> {
        self.fonts
            .db()
            .with_face_data(glyph.font_id(), |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                let id = face.glyph_index('\u{640}')?;
                let advance = f32::from(face.glyph_hor_advance(id)?);
                let scale = glyph.0.font_size / f32::from(face.units_per_em());
                Some((id.0, advance * scale))
            })
            .flatten()
    }

    /// Shape one line. Attributes must not override size or add letter spacing.
    /// # Panics
    /// Panics on size/input/output cap violations or paragraph separators.
    pub fn shape(&mut self, text: &str, attrs: &Attrs<'_>, size_px: f32, out: &mut GlyphRun) {
        assert!(text.len() <= self.limits.text_bytes as usize);
        assert!(!text.contains([
            '\n', '\r', '\u{001c}', '\u{001d}', '\u{001e}', '\u{0085}', '\u{2028}', '\u{2029}'
        ]));
        assert!(attrs.metrics_opt.is_none());
        assert!(attrs.letter_spacing_opt.is_none());
        assert!(size_px.is_finite());
        assert!(size_px > 0.0);
        assert!(size_px <= f32::from(self.limits.size_px));
        out.glyphs.clear();
        out.missing.clear();
        let regular;
        let attrs = if self.style_off(attrs) {
            regular = attrs
                .clone()
                .weight(fontdb::Weight::NORMAL)
                .style(fontdb::Style::Normal);
            &regular
        } else {
            attrs
        };
        if self.shape_simple(text, attrs, size_px, out) {
            return;
        }
        self.buffer
            .set_metrics(Metrics::new(size_px, size_px * 1.25));
        self.buffer.set_rich_text(
            text.graphemes(true).map(|cluster| {
                let family = self.cluster_families.iter().find(|(c, _)| c == cluster);
                (
                    cluster,
                    family.map_or_else(
                        || attrs.clone(),
                        |(_, f)| attrs.clone().family(Family::Name(f)),
                    ),
                )
            }),
            attrs,
            Shaping::Advanced,
            None,
        );
        self.buffer.shape_until_scroll(&mut self.fonts, false);
        for line in self.buffer.layout_runs() {
            for glyph in line.glyphs {
                assert!(out.glyphs.len() < out.limit as usize);
                assert!(glyph.start <= glyph.end);
                assert!(glyph.end <= text.len());
                out.glyphs.push(Glyph(glyph.clone()));
            }
        }
        missing_clusters(text, out);
        // cosmic-text's RTL layout traversal can run right to left. Present one
        // consistent visual ordering, including nested bidi embeddings.
        out.glyphs.sort_unstable_by(|a, b| {
            a.0.x
                .total_cmp(&b.0.x)
                .then_with(|| b.0.start.cmp(&a.0.start))
                .then_with(|| a.0.w.total_cmp(&b.0.w))
        });
    }
}

/// The grapheme clusters of `text` that a missing glyph (id 0) covers.
fn missing_clusters(text: &str, out: &mut GlyphRun) {
    // Only a row with a missing glyph can have missing clusters; skip the
    // per-cluster scan for the rest.
    if !out.glyphs.iter().any(|g| g.glyph_id() == 0) {
        return;
    }
    for (offset, cluster) in text.grapheme_indices(true) {
        let end = offset + cluster.len();
        if out
            .glyphs
            .iter()
            .any(|g| g.glyph_id() == 0 && g.0.start < end && g.0.end > offset)
        {
            assert!(out.missing.len() < out.limit as usize);
            out.missing.push(
                u32::try_from(offset).unwrap_or(u32::MAX)..u32::try_from(end).unwrap_or(u32::MAX),
            );
        }
    }
}

fn load_fonts(fonts: &[&[u8]], limits: Limits) -> Result<fontdb::Database, FontError> {
    if fonts.len() > limits.font_count as usize {
        return Err(FontError::FontLimit);
    }
    let mut db = fontdb::Database::new();
    let mut bytes_total = 0_usize;
    for bytes in fonts {
        bytes_total = bytes_total
            .checked_add(bytes.len())
            .ok_or(FontError::ByteLimit)?;
        if bytes_total > limits.font_bytes as usize {
            return Err(FontError::ByteLimit);
        }
        let count = db.len();
        db.load_font_data(bytes.to_vec());
        if db.len() == count {
            return Err(FontError::InvalidFont);
        }
        if db.len() > limits.font_count as usize {
            return Err(FontError::FontLimit);
        }
    }
    if db.is_empty() {
        return Err(FontError::InvalidFont);
    }
    Ok(db)
}
