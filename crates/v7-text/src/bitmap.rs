use crate::{Engine, Glyph, RasterHinting, fontdb};
use alloc::{collections::BTreeMap, vec::Vec};
use swash::scale::{
    Render, ScaleContext, Source, StrikeWith,
    image::{Content, Image},
};
use swash::zeno::{Angle, Format, Transform};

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
    pub(crate) data: Vec<u8>,
    pub(crate) limit: u32,
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) format: BitmapFormat,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RasterKey {
    pub(crate) font_id: fontdb::ID,
    pub(crate) glyph_id: u16,
    pub(crate) size_bits: u32,
    pub(crate) weight: fontdb::Weight,
    pub(crate) fake_italic: bool,
    pub(crate) disable_hinting: bool,
}

pub(crate) struct RasterCache {
    pub(crate) context: ScaleContext,
    pub(crate) images: BTreeMap<RasterKey, Option<Image>>,
}

impl core::fmt::Debug for RasterCache {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RasterCache")
            .field("entries", &self.images.len())
            .finish_non_exhaustive()
    }
}

impl RasterCache {
    pub(crate) fn new() -> Self {
        Self {
            context: ScaleContext::new(),
            images: BTreeMap::new(),
        }
    }

    pub(crate) fn payload_bytes(&self) -> usize {
        self.images
            .values()
            .filter_map(Option::as_ref)
            .map(|image| image.data.capacity())
            .sum()
    }
}

impl Engine {
    /// Rasterize at an integer glyph origin; apply the shaped offset when placing
    /// this bitmap in the Renderer. Cache misses may allocate inside swash.
    /// # Panics
    /// Panics if the size or bitmap cap is exceeded, or the font is not loaded.
    pub fn rasterize(&mut self, glyph: &Glyph, size_px: f32, out: &mut Bitmap) {
        assert!(size_px.is_finite());
        assert!(size_px > 0.0);
        assert!(size_px <= f32::from(self.limits.size_px));
        assert!(self.fonts.face(glyph.font_id()).is_some());
        let key = RasterKey {
            font_id: glyph.font_id(),
            glyph_id: glyph.glyph_id(),
            size_bits: size_px.to_bits(),
            weight: glyph.font_weight,
            fake_italic: glyph.fake_italic,
            disable_hinting: self.raster_hinting == RasterHinting::Disabled,
        };
        out.data.clear();
        out.left = 0;
        out.top = 0;
        out.width = 0;
        out.height = 0;
        out.format = BitmapFormat::Alpha;
        if let Ok(image) = self.rasterize_varied(glyph, key) {
            if let Some(image) = &image {
                copy(image, out);
            }
            return;
        }
        let cached = self.raster.images.contains_key(&key);
        if !cached {
            if self.raster.images.len() >= self.limits.raster_entries as usize {
                self.raster.images.clear();
            }
            let image = self.fonts.face(key.font_id).and_then(|face| {
                render_swash(&mut self.raster.context, face.swash_font(), key, &[])
            });
            self.raster.images.insert(key, image);
        }
        if let Some(Some(image)) = self.raster.images.get(&key) {
            copy(image, out);
        }
    }
}

#[inline(never)]
pub(crate) fn render_swash(
    context: &mut ScaleContext,
    swash_font: swash::FontRef<'_>,
    key: RasterKey,
    axes: &[crate::variation::Axis],
) -> Option<Image> {
    let mut builder = context
        .builder(swash_font)
        .size(f32::from_bits(key.size_bits))
        .hint(!key.disable_hinting);
    let varied_settings;
    let wght_only;
    if axes.is_empty() {
        let wght = swash::Tag::from_be_bytes(*b"wght");
        if let Some(axis) = swash_font.variations().find_by_tag(wght) {
            let value = f32::from(key.weight.0).clamp(axis.min_value(), axis.max_value());
            wght_only = [swash::Setting { tag: wght, value }];
            builder = builder.variations(wght_only.iter().copied());
        }
    } else {
        varied_settings = crate::variation::settings(&swash_font, f32::from(key.weight.0), axes);
        builder = builder.variations(varied_settings.iter().copied());
    }
    let mut scaler = builder.build();
    Render::new(&[
        Source::ColorOutline(0),
        Source::ColorBitmap(StrikeWith::BestFit),
        Source::Outline,
    ])
    .format(Format::Alpha)
    .transform(
        key.fake_italic
            .then(|| Transform::skew(Angle::from_degrees(14.0), Angle::from_degrees(0.0))),
    )
    .render(&mut scaler, key.glyph_id)
}

/// A swash image into `out`.
/// # Panics
/// Panics when the image exceeds the bitmap's cap or its size does not
/// match its data.
fn copy(image: &Image, out: &mut Bitmap) {
    assert!(image.data.len() <= out.limit as usize);
    out.left = image.placement.left;
    out.top = image.placement.top;
    out.width = image.placement.width;
    out.height = image.placement.height;
    out.format = match image.content {
        Content::Mask => BitmapFormat::Alpha,
        Content::Color => BitmapFormat::Rgba,
        Content::SubpixelMask => BitmapFormat::SubpixelRgba,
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
    out.data.extend_from_slice(&image.data);
}
