//! Nostalgia mode: text drawn with a real bitmap font on an integer pixel grid.
//!
//! A [`BitmapFont`] holds one fixed-size strike (ANAKRON 8x12, read from its
//! sidecar file [`ANAKRON_FILE`], or the system "Terminal" raster font read by
//! the platform layer); [`choose`] decides which one draws. The screen is drawn as
//! if it were made of base-grid cells (8x12) of large square pixels: one whole
//! [`scale`] factor `k` maps each font pixel to `k`x`k` device pixels, so cells
//! are `8k`x`12k` and nothing is ever resampled by a fraction.
//!
//! Characters the bitmap font lacks still go through shaping and the normal
//! font chain. [`Engine::rasterize_grid`] draws them on the same logical grid:
//! thresholded at the logical size, widened to the bitmap font's stem weight,
//! then enlarged by `k`. Joining scripts (Arabic) are the one exception at
//! `k >= 2`: they keep device resolution, where they read far better
//! ([`device_grid`]). Colour emoji are left unchanged.
//!
//! Box drawing, blocks, shades and Powerline come from the sprites, drawn on the
//! base grid and enlarged the same way ([`sprite`]), so they join each other and
//! the bitmap glyphs exactly.
use crate::{Bitmap, BitmapFormat, Engine, Glyph};
use alloc::{format, string::String, vec::Vec};

/// ANAKRON 8x12 (OFL 1.1), molarmanful/ANAKRON@6308ba7 `src/ANAKRON.bdf`, packed by
/// `cargo xtask anakron` into the [`BitmapFont::parse`] format and zlib-compressed,
/// as it ships in the `fonts` folder beside the executable (the optional
/// nostalgia font component, with `ANAKRON-OFL.txt`). It is not compiled in.
pub const ANAKRON_FILE: &str = "anakron-8x12.v7bf.z";
/// Largest inflated table accepted from a sidecar file (ANAKRON's is ~25 KB).
const MAX_TABLE: usize = 1 << 20;

/// Which bitmap strike `v7-nostalgia-font` asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Strike {
    Anakron,
    Terminal,
}

/// Why the ANAKRON sidecar could not be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unavailable {
    /// The file is absent or cannot be read.
    Missing,
    /// The file is there but is not a valid table.
    Corrupt,
}

/// What draws in nostalgia mode, for the inspector.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Anakron,
    Terminal,
    /// `terminal` was requested but Windows cannot provide it.
    AnakronForTerminal,
    /// `anakron` was requested but its file is missing or corrupt.
    TerminalForAnakron(Unavailable),
}

impl Source {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Anakron => "ANAKRON 8x12",
            Self::Terminal => "Terminal raster font (system, 8x12)",
            Self::AnakronForTerminal => "ANAKRON 8x12 (Terminal raster font unavailable)",
            Self::TerminalForAnakron(Unavailable::Missing) => {
                "Terminal raster font (system, 8x12; ANAKRON file missing)"
            }
            Self::TerminalForAnakron(Unavailable::Corrupt) => {
                "Terminal raster font (system, 8x12; ANAKRON file corrupt)"
            }
        }
    }
}

/// The outcome of [`choose`].
#[derive(Debug)]
pub struct Choice {
    /// The strike to draw with; `None` leaves nostalgia mode off.
    pub font: Option<BitmapFont>,
    pub source: Option<Source>,
    /// One line for the debug log when the requested strike could not be used.
    pub note: Option<String>,
}

impl Unavailable {
    const fn describe(self) -> &'static str {
        match self {
            Self::Missing => "is missing or cannot be read",
            Self::Corrupt => "is corrupt",
        }
    }
}

/// ANAKRON from the contents of its sidecar file; `None` means the file is
/// missing.
/// # Errors
/// [`Unavailable::Missing`] without a file, [`Unavailable::Corrupt`] when the
/// contents are not a valid table.
pub fn anakron(file: Option<&[u8]>) -> Result<BitmapFont, Unavailable> {
    BitmapFont::from_file(file.ok_or(Unavailable::Missing)?).ok_or(Unavailable::Corrupt)
}

/// Pick the strike for nostalgia mode. The requested one is loaded first and
/// the other only if it fails (each loader runs at most once): a missing or
/// corrupt ANAKRON file falls back to the Terminal raster font, an unavailable
/// Terminal font to ANAKRON. With neither, nostalgia stays off.
pub fn choose(
    request: Strike,
    anakron: impl FnOnce() -> Result<BitmapFont, Unavailable>,
    terminal: impl FnOnce() -> Result<BitmapFont, String>,
) -> Choice {
    let file = format!("fonts\\{ANAKRON_FILE}");
    let drawn = |font, source| (Some(font), Some(source));
    let ((font, source), note) = match request {
        Strike::Anakron => match anakron() {
            Ok(font) => (drawn(font, Source::Anakron), None),
            Err(why) => {
                let why_text = why.describe();
                match terminal() {
                    Ok(font) => (
                        drawn(font, Source::TerminalForAnakron(why)),
                        Some(format!(
                            "v7-nostalgia-font=anakron: {file} {why_text}; using the Terminal raster font"
                        )),
                    ),
                    Err(reason) => (
                        (None, None),
                        Some(format!(
                            "v7-nostalgia-font=anakron: {file} {why_text} and the Terminal raster font is unavailable ({reason}); nostalgia is off"
                        )),
                    ),
                }
            }
        },
        Strike::Terminal => match terminal() {
            Ok(font) => (drawn(font, Source::Terminal), None),
            Err(reason) => match anakron() {
                Ok(font) => (
                    drawn(font, Source::AnakronForTerminal),
                    Some(format!(
                        "v7-nostalgia-font=terminal: the Terminal raster font is unavailable ({reason}); using ANAKRON"
                    )),
                ),
                Err(why) => (
                    (None, None),
                    Some(format!(
                        "v7-nostalgia-font=terminal: the Terminal raster font is unavailable ({reason}) and {file} {}; nostalgia is off",
                        why.describe()
                    )),
                ),
            },
        },
    };
    Choice { font, source, note }
}

const MAGIC: &[u8; 4] = b"V7BF";
const VERSION: u8 = 1;
/// Largest strike accepted, in font pixels.
pub const MAX_WIDTH: u16 = 32;
pub const MAX_HEIGHT: u16 = 64;
/// Largest scale factor; keeps cells within the Engine's 256 px glyph cap.
pub const MAX_SCALE: u16 = 16;
const MAX_GLYPHS: usize = 65535;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Range {
    start: u32,
    count: u16,
    first: u32,
}

/// One fixed-size bitmap strike. Glyphs are cell-sized (the font's width and
/// height), rows top to bottom, most significant bit leftmost.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BitmapFont {
    width: u16,
    height: u16,
    ascent: u16,
    stride: usize,
    ranges: Vec<Range>,
    rows: Vec<u8>,
    sprites: bool,
}

/// What draws one terminal cell in nostalgia mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellSource {
    /// A glyph of the bitmap font (already mirrored for right-to-left text).
    Bitmap(char),
    /// A Voyager7 sprite on the base grid.
    Sprite(char),
    /// Shaped text from the normal font chain, drawn by [`Engine::rasterize_grid`].
    Text,
}

/// Box drawing, block elements, shades and the four Powerline separators.
#[must_use]
pub fn is_sprite(character: char) -> bool {
    matches!(u32::from(character), 0x2500..=0x259f | 0xe0b0..=0xe0b3)
}

/// The `Bidi_Mirrored` counterpart of a bracket-like character, for glyphs drawn
/// without the shaper inside right-to-left text.
#[must_use]
pub fn mirror(character: char) -> char {
    const PAIRS: [(char, char); 9] = [
        ('(', ')'),
        ('<', '>'),
        ('[', ']'),
        ('{', '}'),
        ('«', '»'),
        ('‹', '›'),
        ('≤', '≥'),
        ('≪', '≫'),
        ('⁅', '⁆'),
    ];
    for (left, right) in PAIRS {
        if character == left {
            return right;
        }
        if character == right {
            return left;
        }
    }
    character
}

impl BitmapFont {
    /// A strike from a sidecar file: the zlib-compressed table that
    /// `cargo xtask anakron` writes, or the raw [`BitmapFont::parse`] format.
    /// `None` for anything damaged, or larger than 1 MiB once inflated.
    #[must_use]
    pub fn from_file(data: &[u8]) -> Option<Self> {
        if data.starts_with(MAGIC) {
            return Self::parse(data);
        }
        let table =
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, MAX_TABLE).ok()?;
        Self::parse(&table)
    }

    /// Parse the packed format written by [`BitmapFont::encode`]: `V7BF`, version,
    /// width, height, ascent, a little-endian u16 range count, then per range a u32
    /// first code point and a u16 length, then every glyph's rows. Rejects
    /// overlapping or unsorted ranges, surrogates and truncated or trailing data.
    #[must_use]
    pub fn parse(data: &[u8]) -> Option<Self> {
        let header = data.get(..10)?;
        if header.get(..4)? != MAGIC || *header.get(4)? != VERSION {
            return None;
        }
        let width = u16::from(*header.get(5)?);
        let height = u16::from(*header.get(6)?);
        let ascent = u16::from(*header.get(7)?);
        if !(1..=MAX_WIDTH).contains(&width) || !(1..=MAX_HEIGHT).contains(&height) {
            return None;
        }
        if ascent > height {
            return None;
        }
        let count = usize::from(u16::from_le_bytes([*header.get(8)?, *header.get(9)?]));
        let table = data.get(10..10 + count * 6)?;
        let mut ranges = Vec::with_capacity(count);
        let mut total = 0_u32;
        let mut next = 0_u32;
        for entry in table.chunks_exact(6) {
            let start = u32::from_le_bytes(entry.get(..4)?.try_into().ok()?);
            let length = u16::from_le_bytes(entry.get(4..6)?.try_into().ok()?);
            let end = start.checked_add(u32::from(length))?;
            if length == 0 || start < next || end > 0x11_0000 {
                return None;
            }
            if start < 0xe000 && end > 0xd800 {
                return None;
            }
            ranges.push(Range {
                start,
                count: length,
                first: total,
            });
            total += u32::from(length);
            next = end;
        }
        if total as usize > MAX_GLYPHS {
            return None;
        }
        let stride = usize::from(width).div_ceil(8);
        let rows = data.get(10 + count * 6..)?;
        if rows.len() != total as usize * usize::from(height) * stride {
            return None;
        }
        Some(
            Self {
                width,
                height,
                ascent,
                stride,
                ranges,
                rows: rows.to_vec(),
                sprites: false,
            }
            .finish(),
        )
    }

    /// Build a strike from cell-sized R8 masks (any non-zero value is lit), for
    /// a font read at run time. Later duplicates of a character are ignored.
    #[must_use]
    pub fn from_masks<'a>(
        width: u16,
        height: u16,
        ascent: u16,
        glyphs: impl IntoIterator<Item = (char, &'a [u8])>,
    ) -> Option<Self> {
        if !(1..=MAX_WIDTH).contains(&width) || !(1..=MAX_HEIGHT).contains(&height) {
            return None;
        }
        if ascent > height {
            return None;
        }
        let size = usize::from(width) * usize::from(height);
        let mut sorted: Vec<(char, &[u8])> = Vec::new();
        for (character, mask) in glyphs {
            if mask.len() != size || sorted.len() == MAX_GLYPHS {
                return None;
            }
            sorted.push((character, mask));
        }
        sorted.sort_by_key(|(character, _)| *character);
        sorted.dedup_by_key(|(character, _)| *character);
        let stride = usize::from(width).div_ceil(8);
        let mut font = Self {
            width,
            height,
            ascent,
            stride,
            ranges: Vec::new(),
            rows: Vec::with_capacity(sorted.len() * usize::from(height) * stride),
            sprites: false,
        };
        for (index, (character, mask)) in sorted.iter().enumerate() {
            let code = u32::from(*character);
            let first = u32::try_from(index).ok()?;
            match font.ranges.last_mut() {
                Some(range)
                    if range.start + u32::from(range.count) == code && range.count < u16::MAX =>
                {
                    range.count += 1;
                }
                _ => font.ranges.push(Range {
                    start: code,
                    count: 1,
                    first,
                }),
            }
            for row in mask.chunks_exact(usize::from(width)) {
                let mut packed = [0_u8; 4];
                for (x, value) in row.iter().enumerate() {
                    if *value != 0 {
                        *packed.get_mut(x / 8)? |= 0x80 >> (x % 8);
                    }
                }
                font.rows.extend_from_slice(packed.get(..stride)?);
            }
        }
        if font.ranges.len() > usize::from(u16::MAX) {
            return None;
        }
        Some(font.finish())
    }

    fn finish(mut self) -> Self {
        self.sprites = (0x2500..=0x259f_u32)
            .chain(0xe0b0..=0xe0b3)
            .filter_map(char::from_u32)
            .all(|c| self.contains(c));
        self
    }

    /// Whether the strike has every sprite character ([`is_sprite`]). Then it
    /// draws them all itself; otherwise the sprites draw the whole range, so
    /// box drawing never mixes two sources whose lines might not meet.
    #[must_use]
    pub const fn covers_sprites(&self) -> bool {
        self.sprites
    }

    /// Who draws a cell holding `text`. Only a lone character can be a bitmap
    /// glyph or a sprite; `rtl` mirrors brackets resolved right-to-left;
    /// `sprites` is false under `--no-sprites`.
    #[must_use]
    pub fn cell_source(&self, text: &str, sprites: bool, rtl: bool) -> CellSource {
        let mut characters = text.chars();
        let (Some(character), None) = (characters.next(), characters.next()) else {
            return CellSource::Text;
        };
        if is_sprite(character) && sprites && !self.sprites {
            return CellSource::Sprite(character);
        }
        let shown = if rtl { mirror(character) } else { character };
        if self.contains(shown) {
            CellSource::Bitmap(shown)
        } else {
            CellSource::Text
        }
    }

    /// The packed form read by [`BitmapFont::parse`].
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(10 + self.ranges.len() * 6 + self.rows.len());
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        for value in [self.width, self.height, self.ascent] {
            out.push(u8::try_from(value).unwrap_or(u8::MAX));
        }
        out.extend_from_slice(
            &u16::try_from(self.ranges.len())
                .unwrap_or(u16::MAX)
                .to_le_bytes(),
        );
        for range in &self.ranges {
            out.extend_from_slice(&range.start.to_le_bytes());
            out.extend_from_slice(&range.count.to_le_bytes());
        }
        out.extend_from_slice(&self.rows);
        out
    }

    /// Cell width in font pixels.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }
    /// Cell height in font pixels.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }
    /// Baseline, in font pixels from the top of the cell.
    #[must_use]
    pub const fn ascent(&self) -> u16 {
        self.ascent
    }
    #[must_use]
    pub fn glyph_count(&self) -> usize {
        self.ranges.iter().map(|r| usize::from(r.count)).sum()
    }

    fn index(&self, character: char) -> Option<usize> {
        let code = u32::from(character);
        let at = self
            .ranges
            .partition_point(|range| range.start + u32::from(range.count) <= code);
        let range = self.ranges.get(at)?;
        (code >= range.start).then(|| (range.first + code - range.start) as usize)
    }

    /// Whether the strike has a glyph for `character`.
    #[must_use]
    pub fn contains(&self, character: char) -> bool {
        self.index(character).is_some()
    }

    /// Whether font pixel (`x`, `y`) of `character`'s glyph is lit.
    #[must_use]
    pub fn pixel(&self, character: char, x: u16, y: u16) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        self.index(character).is_some_and(|index| {
            let row = (index * usize::from(self.height) + usize::from(y)) * self.stride;
            self.rows
                .get(row + usize::from(x / 8))
                .is_some_and(|byte| byte & (0x80 >> (x % 8)) != 0)
        })
    }

    /// Draw `character` into `out`, a `width*scale` by `height*scale` R8 mask of
    /// 0 and 255, each font pixel a `scale`x`scale` block. Returns false (and
    /// clears `out`) when the strike lacks the character.
    /// # Panics
    /// Panics for a scale outside 1..=[`MAX_SCALE`] or a wrongly sized `out`.
    pub fn render(&self, character: char, scale: u16, out: &mut [u8]) -> bool {
        assert!((1..=MAX_SCALE).contains(&scale));
        let width = usize::from(self.width * scale);
        assert_eq!(out.len(), width * usize::from(self.height * scale));
        out.fill(0);
        if !self.contains(character) {
            return false;
        }
        for (index, pixel) in out.iter_mut().enumerate() {
            let x = u16::try_from(index % width).unwrap_or(0) / scale;
            let y = u16::try_from(index / width).unwrap_or(0) / scale;
            if self.pixel(character, x, y) {
                *pixel = 255;
            }
        }
        true
    }

    /// Vertical stem weight in font pixels: the narrowest lit run across the
    /// middle rows of `l` (else `I`, else 1). Fallback glyphs are widened to it.
    #[must_use]
    pub fn stem(&self) -> u16 {
        for character in ['l', 'I'] {
            if !self.contains(character) {
                continue;
            }
            let mut narrowest = u16::MAX;
            for y in self.height / 4..self.ascent.saturating_sub(1) {
                let mut run = 0;
                let mut longest = 0;
                for x in 0..self.width {
                    run = if self.pixel(character, x, y) {
                        run + 1
                    } else {
                        0
                    };
                    longest = longest.max(run);
                }
                if longest > 0 {
                    narrowest = narrowest.min(longest);
                }
            }
            if narrowest != u16::MAX {
                return narrowest;
            }
        }
        1
    }
}

/// The whole-number enlargement for a font size in points at a display DPI:
/// `round(font_size / 12 * dpi / 96)`, at least 1 and at most [`MAX_SCALE`].
/// Voyager7's default 12 pt at 96 DPI is 1 (8x12 cells, like conhost); 150%
/// and 200% DPI give 2. A pure function of its inputs, so font-size actions and
/// DPI changes compose with it.
#[must_use]
pub fn scale(font_size: f32, dpi: u32) -> u16 {
    if !font_size.is_finite() || font_size <= 0.0 || dpi == 0 {
        return 1;
    }
    let dpi = f32::from(u16::try_from(dpi.min(96 * 64)).unwrap_or(96 * 64));
    // k steps up when font_size * dpi reaches (k + 0.5) * 12 * 96.
    let mut steps = 1;
    while steps < MAX_SCALE && font_size * dpi >= f32::from(2 * steps + 1) * 576.0 {
        steps += 1;
    }
    steps
}

/// Enlarge a `width`x`height` R8 mask by `scale` with pixel replication into
/// `out`, which holds `width*scale` by `height*scale` bytes.
/// # Panics
/// Panics on wrongly sized slices or a zero scale.
pub fn upscale(mask: &[u8], width: usize, height: usize, scale: usize, out: &mut [u8]) {
    assert!(scale > 0);
    assert_eq!(mask.len(), width * height);
    assert_eq!(out.len(), width * height * scale * scale);
    let wide = width * scale;
    for (index, pixel) in out.iter_mut().enumerate() {
        let (x, y) = (index % wide / scale, index / wide / scale);
        *pixel = mask.get(y * width + x).copied().unwrap_or(0);
    }
}

/// Classic fake-bold: OR each row of a `width`-wide mask with itself shifted
/// right by 1..=`pixels`. The rightmost `pixels` columns must be spare.
pub fn smear(mask: &mut [u8], width: usize, pixels: usize) {
    if width == 0 || pixels == 0 {
        return;
    }
    for row in mask.chunks_exact_mut(width) {
        for x in (0..width).rev() {
            let lit = (0..=pixels.min(x)).any(|d| row.get(x - d).is_some_and(|v| *v != 0));
            if let Some(pixel) = row.get_mut(x) {
                *pixel = if lit { 255 } else { 0 };
            }
        }
    }
}

/// Whether a cluster keeps device resolution at scale 2 and above: scripts
/// whose letters join (Arabic, Syriac, N'Ko, Mongolian...). On the logical grid
/// a 10-pixel Arabic word turns to blobs; at device resolution it reads well.
#[must_use]
pub fn device_grid(cluster: &str) -> bool {
    cluster
        .chars()
        .any(|c| crate::joining::joins_forward(c) || crate::joining::joins_backward(c))
}

/// Snap a device-pixel offset to the logical grid of `scale`.
#[must_use]
pub fn snap(value: i32, scale: u16) -> i32 {
    let scale = i32::from(scale.max(1));
    let half = scale / 2;
    if value >= 0 {
        (value + half) / scale * scale
    } else {
        -((-value + half) / scale * scale)
    }
}

/// A terminal sprite on the base grid (`width`x`height` font pixels), aliased
/// as on a classic console, then enlarged by `scale` into `out`
/// (`width*scale` by `height*scale`). `scratch` holds `2*width*height` bytes.
/// Returns false when no sprite covers `character`.
/// # Panics
/// Panics on wrongly sized slices or dimensions outside the sprite limits.
pub fn sprite(
    character: char,
    (width, height): (u16, u16),
    scale: u16,
    scratch: &mut [u8],
    out: &mut [u8],
) -> bool {
    let size = usize::from(width) * usize::from(height);
    assert!(scratch.len() >= size * 2);
    let (mask, aliased) = scratch.split_at_mut(size);
    let aliased = aliased.get_mut(..size).unwrap_or_default();
    if !crate::sprite::rasterize(character, width, height, mask)
        && !crate::sprite::rasterize_fallback(character, width, height, mask)
    {
        out.fill(0);
        return false;
    }
    crate::sprite::alias(character, mask, width, aliased);
    upscale(
        aliased,
        usize::from(width),
        usize::from(height),
        usize::from(scale),
        out,
    );
    true
}

/// How [`Engine::rasterize_grid`] draws a fallback glyph.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct PixelGrid {
    /// Device pixels per logical pixel (1..=[`MAX_SCALE`]).
    pub scale: u16,
    /// Extra pixels of horizontal stroke weight, in the grid's own pixels.
    pub smear: u16,
    /// Rasterize at device resolution instead of on the logical grid.
    pub device: bool,
}

impl PixelGrid {
    /// The policy for `cluster` next to `font` drawn at `scale`: logical grid,
    /// smeared to the font's stem weight; joining scripts at device resolution
    /// from scale 2, smeared to the same stem weight in device pixels. At scale
    /// 1 joining scripts are not smeared: at about 12 pixels the extra column
    /// fills the counters of letters such as meem and teh marbuta.
    #[must_use]
    pub fn for_cluster(font: &BitmapFont, scale: u16, cluster: &str) -> Self {
        let stem = font.stem().max(1);
        let joining = device_grid(cluster);
        if scale >= 2 && joining {
            // An outline at device size already has strokes about scale/2+ wide.
            Self {
                scale,
                smear: (stem * scale).saturating_sub(1 + scale / 2),
                device: true,
            }
        } else {
            Self {
                scale,
                smear: if joining { 0 } else { stem - 1 },
                device: false,
            }
        }
    }
}

impl Engine {
    /// The bitmap strike for nostalgia mode, if any.
    #[must_use]
    pub fn bitmap_font(&self) -> Option<&BitmapFont> {
        self.bitmap_font.as_deref()
    }
    /// Shared handle, to carry the strike into a rebuilt Engine.
    #[must_use]
    pub fn bitmap_font_shared(&self) -> Option<alloc::sync::Arc<BitmapFont>> {
        self.bitmap_font.clone()
    }
    /// Select (or clear) the nostalgia bitmap strike. Callers caching bitmaps
    /// must key them on this choice.
    pub fn set_bitmap_font(&mut self, font: Option<alloc::sync::Arc<BitmapFont>>) {
        self.bitmap_font = font;
    }

    /// The logical size (scale 1) at which `attrs`' face fills the bitmap
    /// font's cell height with its ascent and descent: the size for text the
    /// bitmap font lacks. `None` without a bitmap font or a measurable face.
    pub fn nostalgia_size(&mut self, attrs: &crate::Attrs<'_>) -> Option<f32> {
        let height = f32::from(self.bitmap_font()?.height());
        let metrics = self.font_metrics(attrs, 16.0)?;
        let extent = metrics.ascent + metrics.descent;
        (extent > 0.0).then(|| 16.0 * height / extent)
    }

    /// Rasterize a shaped glyph for nostalgia mode. On the logical grid, it is
    /// drawn at `size_px / scale`, every pixel thresholded on or off
    /// ([`crate::alias::alias_mask`]), widened by `smear`, then enlarged by
    /// `scale`, so placement is in whole logical pixels too. At device
    /// resolution it is drawn at `size_px`, thresholded and widened. Colour
    /// bitmaps come back exactly as [`Engine::rasterize`] draws them at `size_px`.
    /// # Panics
    /// Panics on the same conditions as [`Engine::rasterize`], or a scale outside
    /// 1..=[`MAX_SCALE`].
    pub fn rasterize_grid(
        &mut self,
        glyph: &Glyph,
        size_px: f32,
        grid: PixelGrid,
        out: &mut Bitmap,
    ) {
        assert!((1..=MAX_SCALE).contains(&grid.scale));
        let scale = if grid.device { 1 } else { grid.scale };
        self.rasterize(glyph, size_px / f32::from(scale), out);
        if out.format == BitmapFormat::Rgba && scale != 1 {
            self.rasterize(glyph, size_px, out);
        }
        if out.format != BitmapFormat::Alpha || out.width == 0 || out.height == 0 {
            return;
        }
        let (width, height) = (out.width as usize, out.height as usize);
        let pixels = usize::from(grid.smear);
        let wide = width + pixels;
        let mut scratch = core::mem::take(&mut self.grid_scratch);
        scratch.clear();
        scratch.resize(width * height + wide * height, 0);
        let (aliased, widened) = scratch.split_at_mut(width * height);
        crate::alias::alias_mask(&out.data, width, aliased);
        for (target, source) in widened
            .chunks_exact_mut(wide)
            .zip(aliased.chunks_exact(width))
        {
            if let Some(prefix) = target.get_mut(..width) {
                prefix.copy_from_slice(source);
            }
        }
        smear(widened, wide, pixels);
        let scale = usize::from(scale);
        let bytes = wide * height * scale * scale;
        assert!(bytes <= out.limit as usize);
        out.data.clear();
        out.data.resize(bytes, 0);
        upscale(widened, wide, height, scale, &mut out.data);
        let factor = i32::try_from(scale).unwrap_or(1);
        out.left *= factor;
        out.top *= factor;
        out.width = u32::try_from(wide * scale).unwrap_or(0);
        out.height = u32::try_from(height * scale).unwrap_or(0);
        self.grid_scratch = scratch;
    }
}
