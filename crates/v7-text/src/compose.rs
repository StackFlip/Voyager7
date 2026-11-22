//! Small CPU reference compositor. Output and colors use straight RGBA8; source
//! over blends the encoded sRGB channel values (no linear-light conversion).
//! Coverage multiplies source alpha once. Color glyphs retain their own RGB.
//! Backgrounds are drawn first; glyph overhangs clip to the image, not the cell.
//! Construction allocates bounded image/scratch storage. Engine cache misses can
//! still allocate, as documented by `Engine::rasterize`.
use crate::nerd_font::{Constraint, GridMetrics};
use crate::{Bitmap, BitmapFormat, Engine, Glyph, sprite};
use alloc::{vec, vec::Vec};

/// Content at a cell origin. Glyph x/offset are relative to that origin; multiple
/// glyphs in one shaped run may use the same anchor via separate overlay calls.
#[derive(Clone, Copy, Debug)]
pub enum Content<'a> {
    Empty,
    Sprite(char),
    Glyph(&'a Glyph),
    /// A glyph of the Engine's nostalgia bitmap font, enlarged to the cell.
    Bitmap(char),
}
#[derive(Clone, Copy, Debug)]
pub struct Cell<'a> {
    pub content: Content<'a>,
    pub fg: [u8; 4],
    pub bg: [u8; 4],
}
/// Already snapped physical pixel geometry. Baseline is relative to each row top.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub columns: u16,
    pub cell_width: u16,
    pub cell_height: u16,
    pub origin_x: i32,
    pub origin_y: i32,
    pub baseline: i32,
    pub size_px: f32,
}

/// Explicit selector request, independent of Unicode default or font selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Presentation {
    Default,
    Text,
    Emoji,
}
/// Inspect one caller-segmented grapheme (maximum 256 UTF-8 bytes).
/// Default does not imply monochrome: bare lightning is emoji-default.
/// # Panics
/// Panics when a cluster exceeds the bound.
#[must_use]
pub fn requested_presentation(cluster: &str) -> Presentation {
    assert!(cluster.len() <= 256);
    match cluster.chars().last() {
        Some('\u{fe0e}') => Presentation::Text,
        Some('\u{fe0f}') => Presentation::Emoji,
        _ => Presentation::Default,
    }
}

#[derive(Debug)]
pub struct Compositor {
    width: u16,
    height: u16,
    rgba: Vec<u8>,
    mask: Vec<u8>,
    bitmap: Bitmap,
}
impl Compositor {
    /// Allocate an image of at most 4096x8192 pixels (128 MiB), plus 384 KiB scratch.
    /// # Panics
    /// Panics for zero dimensions or width above 4096 or height above 8192.
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        assert!(width > 0);
        assert!(height > 0);
        assert!(width <= 4096);
        assert!(height <= 8192);
        Self {
            width,
            height,
            rgba: vec![0; usize::from(width) * usize::from(height) * 4],
            // A sprite mask and, in nostalgia mode, base-grid scratch.
            mask: vec![0; 2 * 256 * 256],
            bitmap: Bitmap::new(256 * 256 * 4),
        }
    }
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }

    /// Clear and render a row-major grid of at most 65536 cells.
    /// # Panics
    /// Panics for invalid geometry, excessive cell counts, or unsupported sprites.
    pub fn render(&mut self, engine: &mut Engine, cells: &[Cell<'_>], grid: Grid) {
        validate(grid);
        assert!(cells.len() <= 65536);
        self.rgba.fill(0);
        for (index, cell) in cells.iter().enumerate() {
            let (x, y) = origin(index, grid);
            for dy in 0..i32::from(grid.cell_height) {
                for dx in 0..i32::from(grid.cell_width) {
                    self.pixel(x + dx, y + dy, cell.bg);
                }
            }
        }
        for (index, cell) in cells.iter().enumerate() {
            let (x, y) = origin(index, grid);
            match cell.content {
                Content::Empty => {}
                Content::Sprite(character) => self.sprite(engine, character, (x, y), grid, cell.fg),
                Content::Glyph(glyph) => self.overlay_glyph(engine, glyph, (x, y), grid, cell.fg),
                Content::Bitmap(character) => self.bitmap(engine, character, (x, y), grid, cell.fg),
            }
        }
    }

    /// Overlay a shaped glyph after all backgrounds, preserving run placement.
    /// # Panics
    /// Panics for invalid geometry, placement, size or raster cap violations.
    pub fn overlay_glyph(
        &mut self,
        engine: &mut Engine,
        glyph: &Glyph,
        anchor: (i32, i32),
        grid: Grid,
        fg: [u8; 4],
    ) {
        validate(grid);
        assert!(anchor.0.unsigned_abs() <= 1_000_000);
        assert!(anchor.1.unsigned_abs() <= 1_000_000);
        engine.rasterize(glyph, grid.size_px, &mut self.bitmap);
        let (offset_x, offset_y) = glyph.offset();
        let x = anchor.0 + round(glyph.x() + offset_x) + self.bitmap.left();
        let y = anchor.1 + grid.baseline - round(offset_y) - self.bitmap.top();
        self.blit((x, y), fg);
    }

    /// Overlay a glyph sized and aligned by a Nerd Font constraint in `width`
    /// cells ([`Engine::rasterize_constrained`]) at the cell whose top-left is
    /// `anchor`. The shaped pen position is ignored, as in Ghostty. A glyph
    /// without an outline is drawn unconstrained.
    /// # Panics
    /// Panics for invalid geometry, placement, size or raster cap violations.
    pub fn overlay_constrained(
        &mut self,
        engine: &mut Engine,
        glyph: &Glyph,
        anchor: (i32, i32),
        grid: Grid,
        fg: [u8; 4],
        (constraint, width, metrics): (&Constraint, u8, &GridMetrics),
    ) {
        validate(grid);
        assert!(anchor.0.unsigned_abs() <= 1_000_000);
        assert!(anchor.1.unsigned_abs() <= 1_000_000);
        if !engine.rasterize_constrained(
            glyph,
            grid.size_px,
            (constraint, width),
            metrics,
            &mut self.bitmap,
        ) {
            self.overlay_glyph(engine, glyph, anchor, grid, fg);
            return;
        }
        let x = anchor.0 + self.bitmap.left();
        let y = anchor.1 + grid.baseline - self.bitmap.top();
        self.blit((x, y), fg);
    }

    fn blit(&mut self, (x, y): (i32, i32), fg: [u8; 4]) {
        for dy in 0..self.bitmap.height() {
            for dx in 0..self.bitmap.width() {
                let index = (dy * self.bitmap.width() + dx) as usize;
                let color = bitmap_color(&self.bitmap, index, fg);
                self.pixel(
                    x + i32::try_from(dx).unwrap_or(0),
                    y + i32::try_from(dy).unwrap_or(0),
                    color,
                );
            }
        }
    }

    /// Overlay a shaped glyph in nostalgia mode with an explicit pixel policy
    /// ([`Engine::rasterize_grid`]). On the logical grid, its pen position is
    /// snapped to whole logical pixels.
    /// # Panics
    /// Panics for invalid geometry, placement, size or raster cap violations.
    pub fn overlay_glyph_grid(
        &mut self,
        engine: &mut Engine,
        glyph: &Glyph,
        anchor: (i32, i32),
        grid: Grid,
        fg: [u8; 4],
        policy: crate::nostalgia::PixelGrid,
    ) {
        validate(grid);
        engine.rasterize_grid(glyph, grid.size_px, policy, &mut self.bitmap);
        let (offset_x, offset_y) = glyph.offset();
        let (mut dx, mut dy) = (round(glyph.x() + offset_x), round(offset_y));
        if !policy.device {
            dx = crate::nostalgia::snap(dx, policy.scale);
            dy = crate::nostalgia::snap(dy, policy.scale);
        }
        let x = anchor.0 + dx + self.bitmap.left();
        let y = anchor.1 + grid.baseline - dy - self.bitmap.top();
        for row in 0..self.bitmap.height() {
            for column in 0..self.bitmap.width() {
                let index = (row * self.bitmap.width() + column) as usize;
                let color = bitmap_color(&self.bitmap, index, fg);
                self.pixel(
                    x + i32::try_from(column).unwrap_or(0),
                    y + i32::try_from(row).unwrap_or(0),
                    color,
                );
            }
        }
    }

    fn sprite(
        &mut self,
        engine: &Engine,
        character: char,
        (x, y): (i32, i32),
        grid: Grid,
        fg: [u8; 4],
    ) {
        let count = usize::from(grid.cell_width) * usize::from(grid.cell_height);
        assert!(count * 2 <= self.mask.len());
        let (mask, spare) = self.mask.split_at_mut(count);
        if let Some(font) = engine.bitmap_font() {
            let scale = nostalgia_scale(font, grid);
            let base = (font.width(), font.height());
            assert!(crate::nostalgia::sprite(
                character, base, scale, spare, mask
            ));
        } else {
            assert!(sprite::rasterize(
                character,
                grid.cell_width,
                grid.cell_height,
                mask
            ));
        }
        self.mask_cell((x, y), grid, fg);
    }

    fn bitmap(
        &mut self,
        engine: &Engine,
        character: char,
        (x, y): (i32, i32),
        grid: Grid,
        fg: [u8; 4],
    ) {
        let Some(font) = engine.bitmap_font() else {
            unreachable!("Content::Bitmap needs a bitmap font");
        };
        let scale = nostalgia_scale(font, grid);
        let count = usize::from(grid.cell_width) * usize::from(grid.cell_height);
        let mask = self.mask.get_mut(..count).unwrap_or_default();
        assert!(font.render(character, scale, mask));
        self.mask_cell((x, y), grid, fg);
    }

    fn mask_cell(&mut self, (x, y): (i32, i32), grid: Grid, fg: [u8; 4]) {
        for dy in 0..grid.cell_height {
            for dx in 0..grid.cell_width {
                let index = usize::from(dy) * usize::from(grid.cell_width) + usize::from(dx);
                let mut color = fg;
                color[3] = multiply(fg[3], self.mask.get(index).copied().unwrap_or(0));
                self.pixel(x + i32::from(dx), y + i32::from(dy), color);
            }
        }
    }

    fn pixel(&mut self, x: i32, y: i32, source: [u8; 4]) {
        if x < 0 || y < 0 || x >= i32::from(self.width) || y >= i32::from(self.height) {
            return;
        }
        let index = (usize::try_from(y).unwrap_or(0) * usize::from(self.width)
            + usize::try_from(x).unwrap_or(0))
            * 4;
        assert!(index + 4 <= self.rgba.len());
        if let Some(target) = self.rgba.get_mut(index..index + 4) {
            let alpha = u32::from(source[3]);
            let background = u32::from(target.get(3).copied().unwrap_or(0)) * (255 - alpha);
            let total = alpha * 255 + background;
            for (dest, channel) in target.iter_mut().take(3).zip(source) {
                let numerator = u32::from(channel) * alpha * 255 + u32::from(*dest) * background;
                *dest = u8::try_from((numerator + total / 2).checked_div(total).unwrap_or(0))
                    .unwrap_or(255);
            }
            if let Some(dest) = target.get_mut(3) {
                *dest = u8::try_from((total + 127) / 255).unwrap_or(255);
            }
        }
    }
}
/// The scale that makes the bitmap font's cell exactly the grid cell.
fn nostalgia_scale(font: &crate::nostalgia::BitmapFont, grid: Grid) -> u16 {
    let scale = grid.cell_height / font.height();
    assert!(scale >= 1);
    assert_eq!(grid.cell_width, font.width() * scale);
    assert_eq!(grid.cell_height, font.height() * scale);
    scale
}
fn validate(grid: Grid) {
    assert!(grid.columns > 0);
    assert!(grid.cell_width > 0);
    assert!(grid.cell_width <= 256);
    assert!(grid.cell_height > 0);
    assert!(grid.cell_height <= 256);
    assert!(grid.origin_x.unsigned_abs() <= 1_000_000);
    assert!(grid.origin_y.unsigned_abs() <= 1_000_000);
    assert!(grid.baseline.unsigned_abs() <= 256);
    assert!(grid.size_px.is_finite());
    assert!(grid.size_px > 0.0);
    assert!(grid.size_px <= 256.0);
}
fn origin(index: usize, grid: Grid) -> (i32, i32) {
    let index = i32::try_from(index).unwrap_or(0);
    (
        grid.origin_x + index % i32::from(grid.columns) * i32::from(grid.cell_width),
        grid.origin_y + index / i32::from(grid.columns) * i32::from(grid.cell_height),
    )
}
fn multiply(a: u8, b: u8) -> u8 {
    u8::try_from((u16::from(a) * u16::from(b) + 127) / 255).unwrap_or(255)
}
fn round(value: f32) -> i32 {
    assert!(value.is_finite());
    assert!(value.abs() <= 1_000_000.0);
    // Bounded float-to-pixel conversion; half pixels round away from zero.
    #[allow(clippy::cast_possible_truncation)]
    {
        (value + if value >= 0.0 { 0.5 } else { -0.5 }) as i32
    }
}
fn bitmap_color(bitmap: &Bitmap, index: usize, fg: [u8; 4]) -> [u8; 4] {
    let data = bitmap.data();
    match bitmap.format() {
        BitmapFormat::Alpha => {
            assert!(index < data.len());
            [
                fg[0],
                fg[1],
                fg[2],
                multiply(fg[3], data.get(index).copied().unwrap_or(0)),
            ]
        }
        BitmapFormat::Rgba => {
            let index = index * 4;
            assert!(index + 4 <= data.len());
            [
                data.get(index).copied().unwrap_or(0),
                data.get(index + 1).copied().unwrap_or(0),
                data.get(index + 2).copied().unwrap_or(0),
                multiply(fg[3], data.get(index + 3).copied().unwrap_or(0)),
            ]
        }
        BitmapFormat::SubpixelRgba => {
            let index = index * 4;
            assert!(index + 4 <= data.len());
            let coverage = u8::try_from(
                (u16::from(data.get(index).copied().unwrap_or(0))
                    + u16::from(data.get(index + 1).copied().unwrap_or(0))
                    + u16::from(data.get(index + 2).copied().unwrap_or(0)))
                    / 3,
            )
            .unwrap_or(255);
            [fg[0], fg[1], fg[2], multiply(fg[3], coverage)]
        }
    }
}
