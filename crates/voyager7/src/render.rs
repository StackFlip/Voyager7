use crate::{platform, screen::Screen};
use alloc::{format, string::String, vec, vec::Vec};
use v7_core::{
    Cell, Column, ColumnCount, DisplayScale, Geometry, GridSize, LogicalPx, Row, RowCount,
    ViewportOrigin,
};
use v7_gpu_d3d11::{ATLAS_SIZE, INSTANCE_CAP, Instance, Renderer};
use v7_text::{Attrs, Bitmap, BitmapFormat, Engine, Family, Glyph, GlyphRun};

pub fn render(
    dump: &str,
    font: &str,
    output: Option<&String>,
    warp: bool,
    smoke: bool,
    start: i64,
) -> Result<(), ()> {
    let screen = Screen::parse(dump)?;
    let mut engine = crate::fonts::configure(&screen, font)?;
    let attrs = Attrs::new().family(Family::Monospace);
    let geometry = geometry(&screen, &mut engine, &attrs)?;
    let rect = geometry.grid_rect();
    let width = u32::try_from(rect.width().0).map_err(|_| ())?;
    let height = u32::try_from(rect.height().0).map_err(|_| ())?;
    let window = if output.is_none() {
        Some(platform::Window::open(smoke).map_err(|_| ())?)
    } else {
        None
    };
    if let Some(window) = &window {
        window.set_client_size(width, height).map_err(|_| ())?;
    }
    let mut renderer = Renderer::new(
        window.as_ref().map(platform::Window::handle),
        width,
        height,
        warp,
    )
    .map_err(|code| platform::debug(&format!("D3D create {code:08x}\n")))?;
    let mut frame = Frame::new(width, height);
    frame.build(&screen, geometry, &mut engine, &attrs)?;
    renderer
        .configure(&frame.atlas, &frame.instances)
        .map_err(|_| ())?;
    renderer
        .paint()
        .map_err(|code| platform::debug(&format!("D3D paint {code:08x}\n")))?;
    let report = format!(
        "path={} feature-level={:04x} size={}x{} cell={}x{} draw-calls=1 paint-allocations=0 missing-clusters={} color-glyphs={}\n",
        if renderer.warp { "WARP" } else { "hardware" },
        renderer.feature_level,
        width,
        height,
        geometry.cell_width_px().0,
        geometry.cell_height_px().0,
        frame.missing_clusters,
        frame.color_glyphs
    );
    let report = format!(
        "{}first-frame-us={}\n",
        report,
        platform::fonts::elapsed_us(start)
    );
    platform::debug(&report);
    let allocations = platform::allocation_count();
    for _ in 0..8 {
        renderer.paint().map_err(|_| ())?;
    }
    assert_eq!(platform::allocation_count(), allocations);
    if let Some(output) = output {
        platform::write_file(output, &renderer.bitmap().map_err(|_| ())?).map_err(|_| ())?;
        platform::write_file(&format!("{output}.txt"), report.as_bytes()).map_err(|_| ())?;
    }
    if let Some(mut window) = window {
        // Application-owned, intentionally unbounded event loop; each paint is fixed-cap.
        while window.dispatch().map_err(|_| ())? {
            renderer.paint().map_err(|_| ())?;
        }
    }
    Ok(())
}
fn geometry(screen: &Screen, engine: &mut Engine, attrs: &Attrs<'_>) -> Result<Geometry, ()> {
    let metrics = engine.font_metrics(attrs, 16.0).ok_or(())?;
    Ok(Geometry::new(
        v7_core::FontMetrics {
            advance: LogicalPx(f64::from(metrics.advance)),
            ascent: LogicalPx(f64::from(metrics.ascent)),
            descent: LogicalPx(f64::from(metrics.descent)),
            line_gap: LogicalPx(f64::from(metrics.line_gap)),
            underline_offset: LogicalPx(1.0),
            strikethrough_offset: LogicalPx(-5.0),
            decoration_thickness: LogicalPx(1.0),
        },
        GridSize {
            columns: ColumnCount(screen.cols),
            rows: RowCount(screen.rows),
        },
        DisplayScale(f64::from(platform::system_dpi()) / 96.0),
        ViewportOrigin {
            x: LogicalPx(0.0),
            y: LogicalPx(0.0),
        },
    ))
}
#[derive(Clone, Copy, Debug)]
struct Raster {
    uv: [f32; 4],
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}
#[derive(Debug)]
struct Frame {
    cache: Vec<(Glyph, Raster)>,
    atlas: Vec<u8>,
    instances: Vec<Instance>,
    x: u32,
    y: u32,
    row_height: u32,
    width: u32,
    height: u32,
    missing_clusters: usize,
    color_glyphs: usize,
}
impl Frame {
    fn new(width: u32, height: u32) -> Self {
        let mut atlas = vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize];
        if let Some(pixel) = atlas.first_mut() {
            *pixel = 255;
        }
        Self {
            cache: Vec::with_capacity(4096),
            atlas,
            instances: Vec::with_capacity(INSTANCE_CAP),
            x: 1,
            y: 1,
            row_height: 0,
            width,
            height,
            missing_clusters: 0,
            color_glyphs: 0,
        }
    }
    fn quad(&mut self, rect: [i32; 4], uv: [f32; 4], color: [u8; 3]) {
        assert!(self.instances.len() < INSTANCE_CAP);
        let [left, top, right, bottom] = rect;
        self.instances.push(Instance {
            rect: [
                f32::from(i16::try_from(left).unwrap_or(i16::MAX)) * 2.0
                    / f32::from(u16::try_from(self.width).unwrap_or(u16::MAX))
                    - 1.0,
                1.0 - f32::from(i16::try_from(top).unwrap_or(i16::MAX)) * 2.0
                    / f32::from(u16::try_from(self.height).unwrap_or(u16::MAX)),
                f32::from(i16::try_from(right).unwrap_or(i16::MAX)) * 2.0
                    / f32::from(u16::try_from(self.width).unwrap_or(u16::MAX))
                    - 1.0,
                1.0 - f32::from(i16::try_from(bottom).unwrap_or(i16::MAX)) * 2.0
                    / f32::from(u16::try_from(self.height).unwrap_or(u16::MAX)),
            ],
            uv,
            color: [
                f32::from(color[0]) / 255.0,
                f32::from(color[1]) / 255.0,
                f32::from(color[2]) / 255.0,
                1.0,
            ],
        });
    }
    fn build(
        &mut self,
        screen: &Screen,
        geometry: Geometry,
        engine: &mut Engine,
        attrs: &Attrs<'_>,
    ) -> Result<(), ()> {
        self.backgrounds(screen, geometry)?;
        // Shape contiguous same-color runs, preserving Arabic context and VT wide-cell allocation.
        let mut run = GlyphRun::new(4096);
        let mut bitmap = Bitmap::new(256 * 256 * 4);
        let metrics = engine.font_metrics(attrs, 16.0).ok_or(())?;
        let size = 16.0 * f32::from(u16::try_from(geometry.cell_width_px().0).map_err(|_| ())?)
            / metrics.advance;
        for row in 0..screen.rows {
            let mut column = 0;
            while column < screen.cols {
                let first = screen
                    .cells
                    .get(usize::from(row) * usize::from(screen.cols) + usize::from(column))
                    .ok_or(())?;
                let color = first.foreground;
                let mut text = String::new();
                let mut mapping = Vec::new();
                while column < screen.cols {
                    let source = screen
                        .cells
                        .get(usize::from(row) * usize::from(screen.cols) + usize::from(column))
                        .ok_or(())?;
                    if source.foreground != color {
                        break;
                    }
                    if source.wide != 2 && source.wide != 3 {
                        mapping.push((text.len(), column));
                        text.push_str(if source.text.is_empty() {
                            " "
                        } else {
                            &source.text
                        });
                    }
                    if text.len() > 16 * 1024 {
                        return Err(());
                    }
                    column += 1;
                }
                engine.shape(&text, attrs, size, &mut run);
                self.missing_clusters += run.missing_clusters().len();
                for glyph in run.glyphs() {
                    let col = mapping
                        .iter()
                        .rev()
                        .find(|(byte, _)| *byte <= glyph.cluster().start as usize)
                        .ok_or(())?
                        .1;
                    let baseline = geometry.glyph_baseline(Cell {
                        column: Column(col),
                        row: Row(row),
                    });
                    let raster = self.raster(engine, glyph, size, &mut bitmap)?;
                    if raster.width == 0 || raster.height == 0 {
                        continue;
                    }
                    let uv = raster.uv;
                    let (dx, dy) = glyph.offset();
                    let left = baseline.x.0 + raster.left + round_pixel(dx);
                    let top = baseline.y.0 - raster.top - round_pixel(dy);
                    self.quad(
                        [left, top, left + raster.width, top + raster.height],
                        uv,
                        color,
                    );
                }
            }
        }
        Ok(())
    }
    // The Frame fixes size, normal weight/style, no variations, disabled hinting,
    // alpha rendering and integer raster origin. Color is applied only in the shader.
    // A font/size/style change builds a new Frame, invalidating every cached entry.
    fn raster(
        &mut self,
        engine: &mut Engine,
        glyph: &Glyph,
        size: f32,
        bitmap: &mut Bitmap,
    ) -> Result<Raster, ()> {
        if let Some((_, raster)) = self
            .cache
            .iter()
            .find(|(key, _)| key.font_id() == glyph.font_id() && key.glyph_id() == glyph.glyph_id())
        {
            return Ok(*raster);
        }
        assert!(self.cache.len() < 4096);
        engine.rasterize(glyph, size, bitmap);
        if bitmap.format() == BitmapFormat::Rgba {
            self.color_glyphs += 1;
        }
        let raster = Raster {
            uv: if bitmap.width() > 0 && bitmap.height() > 0 {
                self.insert(bitmap)?
            } else {
                [0.0; 4]
            },
            left: bitmap.left(),
            top: bitmap.top(),
            width: i32::try_from(bitmap.width()).map_err(|_| ())?,
            height: i32::try_from(bitmap.height()).map_err(|_| ())?,
        };
        self.cache.push((glyph.clone(), raster));
        Ok(raster)
    }
    fn backgrounds(&mut self, screen: &Screen, geometry: Geometry) -> Result<(), ()> {
        for row in 0..screen.rows {
            for column in 0..screen.cols {
                let source = screen
                    .cells
                    .get(usize::from(row) * usize::from(screen.cols) + usize::from(column))
                    .ok_or(())?;
                let cell = Cell {
                    column: Column(column),
                    row: Row(row),
                };
                let rect = geometry.cell_rect(cell);
                self.quad(
                    [rect.left.0, rect.top.0, rect.right.0, rect.bottom.0],
                    [0.5 / 2048.0; 4],
                    source.background,
                );
            }
        }
        Ok(())
    }
    fn insert(&mut self, bitmap: &Bitmap) -> Result<[f32; 4], ()> {
        let width = bitmap.width();
        let height = bitmap.height();
        if width + 2 >= ATLAS_SIZE || height + 2 >= ATLAS_SIZE {
            return Err(());
        }
        if self.x + width + 1 >= ATLAS_SIZE {
            self.x = 1;
            self.y += self.row_height + 1;
            self.row_height = 0;
        }
        if self.y + height + 1 >= ATLAS_SIZE {
            return Err(());
        }
        let mask: Vec<u8>;
        let data = if bitmap.format() == BitmapFormat::Alpha {
            bitmap.data()
        } else {
            mask = bitmap
                .data()
                .chunks_exact(4)
                .map(|pixel| pixel.get(3).copied().unwrap_or(0))
                .collect();
            &mask
        };
        for (row, source) in data.chunks_exact(width as usize).enumerate() {
            let start = (self.y as usize + row) * ATLAS_SIZE as usize + self.x as usize;
            self.atlas
                .get_mut(start..start + source.len())
                .ok_or(())?
                .copy_from_slice(source);
        }
        let uv = [
            f32::from(u16::try_from(self.x).unwrap_or(u16::MAX)) / 2048.0,
            f32::from(u16::try_from(self.y).unwrap_or(u16::MAX)) / 2048.0,
            f32::from(u16::try_from(self.x + width).unwrap_or(u16::MAX)) / 2048.0,
            f32::from(u16::try_from(self.y + height).unwrap_or(u16::MAX)) / 2048.0,
        ];
        self.x += width + 1;
        self.row_height = self.row_height.max(height);
        Ok(uv)
    }
}

// Bounded nearest-pixel conversion without a platform math/CRT import.
fn round_pixel(value: f32) -> i32 {
    assert!(value.is_finite());
    assert!(value.abs() < 32768.0);
    let mut remainder = value.abs();
    let mut result = 0_i32;
    for bit in (0..15).rev() {
        let step = 1_i16 << bit;
        if remainder >= f32::from(step) {
            remainder -= f32::from(step);
            result += i32::from(step);
        }
    }
    if remainder >= 0.5 {
        result += 1;
    }
    if value < 0.0 { -result } else { result }
}
