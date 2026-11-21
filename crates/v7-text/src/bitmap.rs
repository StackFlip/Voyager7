use crate::{Engine, Glyph};
use alloc::vec::Vec;
use cosmic_text::{CacheKey, SwashContent};

/// Pixel encoding. Color pixels are RGBA, as returned by swash.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BitmapFormat {
    #[default]
    Alpha,
    Rgba,
    SubpixelRgba,
}

/// Caller-owned raster output. Placement is relative to the glyph origin:
/// left is rightward, top is upward from the baseline. Rows run top to bottom.
#[derive(Debug)]
pub struct Bitmap {
    data: Vec<u8>,
    limit: u32,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    format: BitmapFormat,
}

impl Bitmap {
    /// # Panics
    /// Panics if the cap is zero.
    #[must_use]
    pub fn new(bytes: u32) -> Self {
        assert!(bytes > 0);
        Self {
            data: Vec::with_capacity(bytes as usize),
            limit: bytes,
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            format: BitmapFormat::Alpha,
        }
    }
    #[must_use]
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    #[must_use]
    pub const fn left(&self) -> i32 {
        self.left
    }
    #[must_use]
    pub const fn top(&self) -> i32 {
        self.top
    }
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }
    #[must_use]
    pub const fn format(&self) -> BitmapFormat {
        self.format
    }
}

impl Engine {
    /// Rasterize at an integer glyph origin; apply the shaped offset when placing
    /// this bitmap in the Renderer. Cache misses may allocate inside cosmic-text.
    /// # Panics
    /// Panics if the size or bitmap cap is exceeded, or the font is not loaded.
    pub fn rasterize(&mut self, glyph: &Glyph, size_px: f32, out: &mut Bitmap) {
        assert!(size_px.is_finite());
        assert!(size_px > 0.0);
        assert!(size_px <= f32::from(self.limits.size_px));
        assert!(self.fonts.db().face(glyph.font_id()).is_some());
        let mut flags = glyph.0.cache_key_flags;
        flags.set(
            cosmic_text::CacheKeyFlags::DISABLE_HINTING,
            self.raster_hinting == crate::RasterHinting::Disabled,
        );
        let (key, _, _) = CacheKey::new(
            glyph.font_id(),
            glyph.glyph_id(),
            size_px,
            (0.0, 0.0),
            glyph.0.font_weight,
            flags,
        );
        let evict = !self.cache.image_cache.contains_key(&key)
            && self.cache.image_cache.len() >= self.limits.raster_entries as usize;
        if evict {
            self.cache.image_cache.clear();
        }
        out.data.clear();
        out.left = 0;
        out.top = 0;
        out.width = 0;
        out.height = 0;
        out.format = BitmapFormat::Alpha;
        if let Some(image) = self.cache.get_image(&mut self.fonts, key) {
            assert!(image.data.len() <= out.limit as usize);
            out.left = image.placement.left;
            out.top = image.placement.top;
            out.width = image.placement.width;
            out.height = image.placement.height;
            out.format = match image.content {
                SwashContent::Mask => BitmapFormat::Alpha,
                SwashContent::Color => BitmapFormat::Rgba,
                SwashContent::SubpixelMask => BitmapFormat::SubpixelRgba,
            };
            let channels = if out.format == BitmapFormat::Alpha {
                1
            } else {
                4
            };
            assert_eq!(
                u64::from(out.width) * u64::from(out.height) * channels,
                image.data.len() as u64
            );
            if out.format == BitmapFormat::Alpha
                && self.raster_antialias == crate::RasterAntialias::Disabled
            {
                // swash keeps the anti-aliased mask cached; only the copy is aliased.
                out.data.resize(image.data.len(), 0);
                crate::alias::alias_mask(&image.data, out.width as usize, &mut out.data);
            } else {
                out.data.extend_from_slice(&image.data);
            }
        }
    }
}
