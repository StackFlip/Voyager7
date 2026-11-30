//! CPU Text Engine over caller-supplied fonts. No filesystem or platform services.
//!
//! Sizes and advances are pixels. Shape one paragraph at a time; output is ordered
//! from left to right on screen, with byte ranges into the original UTF-8 input.
//! harfrust and swash own internal scratch allocations; see the allocation integration test.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
pub use attrs::{Attrs, Family, Feature, FeatureTag, FontFeatures, fontdb};
pub use unicode_segmentation::UnicodeSegmentation;

pub mod alias;
mod attrs;
pub mod bidi;
mod bitmap;
pub mod compose;
pub mod discovery;
mod emoji_data;
mod fonts;
mod joining;
pub mod metrics;
pub mod nerd_font;
pub mod nostalgia;
mod reconfigure;
mod shape;
mod simple;
pub mod sprite;
pub mod variation;
pub use bitmap::{Bitmap, BitmapFormat};

/// Resource caps. Defaults accommodate a long terminal row and 256px glyphs.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub font_count: u32,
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
pub struct Glyph {
    pub(crate) id: u16,
    pub(crate) font_id: fontdb::ID,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) x: f32,
    pub(crate) w: f32,
    pub(crate) x_offset: f32,
    pub(crate) y_offset: f32,
    pub(crate) font_size: f32,
    pub(crate) font_weight: fontdb::Weight,
    pub(crate) rtl: bool,
    pub(crate) fake_italic: bool,
}

impl Glyph {
    #[must_use]
    pub const fn glyph_id(&self) -> u16 {
        self.id
    }
    #[must_use]
    pub const fn font_id(&self) -> fontdb::ID {
        self.font_id
    }
    #[must_use]
    pub fn cluster(&self) -> core::ops::Range<u32> {
        // The engine bounds every line to u32 bytes before shaping.
        u32::try_from(self.start).unwrap_or(u32::MAX)..u32::try_from(self.end).unwrap_or(u32::MAX)
    }
    #[must_use]
    pub const fn advance(&self) -> f32 {
        self.w
    }
    #[must_use]
    pub const fn x(&self) -> f32 {
        self.x
    }
    /// The weight it was shaped with (400 regular, 700 bold).
    #[must_use]
    pub const fn weight(&self) -> u16 {
        self.font_weight.0
    }
    #[must_use]
    pub fn offset(&self) -> (f32, f32) {
        (
            self.x_offset * self.font_size,
            self.y_offset * self.font_size,
        )
    }
    /// This glyph's font, size and attributes drawing `glyph_id` at `x` instead.
    pub(crate) fn substitute(&self, glyph_id: u16, x: f32, advance: f32) -> Self {
        let mut glyph = self.clone();
        glyph.id = glyph_id;
        glyph.x = x;
        glyph.w = advance;
        glyph.x_offset = 0.0;
        glyph.y_offset = 0.0;
        glyph
    }
    #[must_use]
    pub const fn direction(&self) -> Direction {
        if self.rtl {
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
    pub(crate) fonts: fonts::FontStore,
    pub(crate) shape: shape::ShapeState,
    pub(crate) raster: bitmap::RasterCache,
    limits: Limits,
    font_bytes: usize,
    cluster_families: Vec<(String, String)>,
    raster_hinting: RasterHinting,
    bitmap_font: Option<Arc<nostalgia::BitmapFont>>,
    grid_scratch: Vec<u8>,
    simple: Option<simple::SimpleText>,
    /// `font-variation*` axes and their rasters; None without any.
    varied: Option<alloc::boxed::Box<variation::Varied>>,
    /// `font-style* = false`: bold, italic and bold italic text that draws
    /// in the regular style instead (index 0 is never off).
    styles_off: [bool; 4],
}

impl Engine {
    pub(crate) fn from_store(fonts: fonts::FontStore, limits: Limits, font_bytes: usize) -> Self {
        Self {
            fonts,
            shape: shape::ShapeState::new(),
            raster: bitmap::RasterCache::new(),
            limits,
            font_bytes,
            cluster_families: Vec::new(),
            raster_hinting: RasterHinting::default(),
            bitmap_font: None,
            grid_scratch: Vec::new(),
            simple: None,
            varied: None,
            styles_off: [false; 4],
        }
    }

    /// Resolve the font recorded on an actual shaped glyph.
    #[must_use]
    pub fn face_name(&self, glyph: &Glyph) -> String {
        self.fonts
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
        let store = load_fonts(fonts, limits)?;
        let fonts_bytes = fonts.iter().map(|b| b.len()).sum();
        Ok(Self::from_store(store, limits, fonts_bytes))
    }

    /// The kashida (U+0640 ARABIC TATWEEL) in `glyph`'s font: glyph id and advance
    /// in pixels at `glyph`'s size, or `None` when the font has no kashida.
    pub(crate) fn kashida(&self, glyph: &Glyph) -> Option<(u16, f32)> {
        use read_fonts::TableProvider;
        let entry = self.fonts.face(glyph.font_id())?;
        let face = read_fonts::FontRef::from_index(entry.bytes(), entry.index).ok()?;
        let id = face.cmap().ok()?.map_codepoint('\u{640}')?;
        let advance = f32::from(face.hmtx().ok()?.advance(id)?);
        let upem = face.head().ok()?.units_per_em();
        if upem == 0 {
            return None;
        }
        let scale = glyph.font_size / f32::from(upem);
        Some((u16::try_from(id.to_u32()).ok()?, advance * scale))
    }

    /// Shape one line.
    /// # Panics
    /// Panics on size/input/output cap violations or paragraph separators.
    pub fn shape(&mut self, text: &str, attrs: &Attrs<'_>, size_px: f32, out: &mut GlyphRun) {
        assert!(text.len() <= self.limits.text_bytes as usize);
        assert!(!text.contains([
            '\n', '\r', '\u{001c}', '\u{001d}', '\u{001e}', '\u{0085}', '\u{2028}', '\u{2029}'
        ]));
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
        self.shape.shape_line(
            &mut self.fonts,
            &self.cluster_families,
            text,
            attrs,
            size_px,
            out,
        );
        if out.glyphs.iter().any(|g| g.glyph_id() == 0) {
            for (offset, cluster) in text.grapheme_indices(true) {
                let end = offset + cluster.len();
                if out
                    .glyphs
                    .iter()
                    .any(|g| g.glyph_id() == 0 && g.start < end && g.end > offset)
                {
                    assert!(out.missing.len() < out.limit as usize);
                    out.missing.push(
                        u32::try_from(offset).unwrap_or(u32::MAX)
                            ..u32::try_from(end).unwrap_or(u32::MAX),
                    );
                }
            }
        }
        shape::sort_by(
            &mut out.glyphs,
            &mut self.shape.sort_order,
            &mut self.shape.sort_tmp,
            |a, b| {
                a.x.total_cmp(&b.x)
                    .then_with(|| b.start.cmp(&a.start))
                    .then_with(|| a.w.total_cmp(&b.w))
            },
        );
    }
}

fn load_fonts(fonts: &[&[u8]], limits: Limits) -> Result<fonts::FontStore, FontError> {
    if fonts.len() > limits.font_count as usize {
        return Err(FontError::FontLimit);
    }
    let mut store = fonts::FontStore::new();
    let mut bytes_total = 0_usize;
    for bytes in fonts {
        bytes_total = bytes_total
            .checked_add(bytes.len())
            .ok_or(FontError::ByteLimit)?;
        if bytes_total > limits.font_bytes as usize {
            return Err(FontError::ByteLimit);
        }
        let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(bytes.to_vec());
        store.load_source(shared, limits.font_count as usize)?;
    }
    if store.len() == 0 {
        return Err(FontError::InvalidFont);
    }
    Ok(store)
}
