//! Drawing a glyph under a [`Constraint`]: Ghostty's `FreeType` path
//! (`src/font/face/freetype.zig`, `renderGlyph`) on swash outlines and zeno.
use super::{Constraint, GlyphSize, GridMetrics, Size};
use crate::{Bitmap, BitmapFormat, Engine, Glyph};
use cosmic_text::{CacheKey, CacheKeyFlags};
use zeno::{Command, Format, Mask, Origin, Point, Transform};

impl Engine {
    /// Rasterize `glyph` resized and aligned by `constraint` within `width`
    /// cells of `metrics`. Unlike [`Engine::rasterize`], the placement is
    /// relative to the cell's pen origin (its left edge on the baseline): the
    /// shaped x position and offsets do not apply. Outlines are unhinted, as in
    /// Ghostty, since hinting does not survive the resize.
    ///
    /// Returns false, with `out` empty, when the glyph has no outline (bitmap
    /// strikes); draw it with [`Engine::rasterize`] instead. A blank outline
    /// returns true with an empty bitmap.
    /// # Panics
    /// Panics if the size or bitmap cap is exceeded, or the font is not loaded.
    pub fn rasterize_constrained(
        &mut self,
        glyph: &Glyph,
        size_px: f32,
        (constraint, width): (&Constraint, u8),
        metrics: &GridMetrics,
        out: &mut Bitmap,
    ) -> bool {
        assert!(size_px.is_finite());
        assert!(size_px > 0.0);
        assert!(size_px <= f32::from(self.limits.size_px));
        assert!(self.fonts.db().face(glyph.font_id()).is_some());
        let (key, _, _) = CacheKey::new(
            glyph.font_id(),
            glyph.glyph_id(),
            size_px,
            (0.0, 0.0),
            glyph.0.font_weight,
            glyph.0.cache_key_flags | CacheKeyFlags::DISABLE_HINTING,
        );
        let commands = &mut self.cache.outline_command_cache;
        if !commands.contains_key(&key) && commands.len() >= self.limits.raster_entries as usize {
            commands.clear();
        }
        out.data.clear();
        out.left = 0;
        out.top = 0;
        out.width = 0;
        out.height = 0;
        out.format = BitmapFormat::Alpha;
        let Some(commands) = self.cache.get_outline_commands(&mut self.fonts, key) else {
            return false;
        };
        let Some(transform) = place(commands, constraint, width, metrics) else {
            return true;
        };
        let limit = out.limit as usize;
        let data = &mut out.data;
        let mut fits = true;
        let mut mask = Mask::new(commands);
        mask.format(Format::Alpha)
            .origin(Origin::BottomLeft)
            .transform(Some(transform))
            .inspect(|format, w, h| {
                let bytes = format.buffer_size(w, h);
                fits = bytes <= limit;
                if fits {
                    data.resize(bytes, 0);
                }
            });
        assert!(fits, "constrained glyph exceeds the bitmap cap");
        let placement = mask.render_into(data, None);
        out.left = placement.left;
        out.top = placement.top;
        out.width = placement.width;
        out.height = placement.height;
        true
    }
}

/// The outline transform that moves `commands` (pixels, y up from the
/// baseline) to their constrained box, or `None` for a blank outline.
fn place(
    commands: &[Command],
    constraint: &Constraint,
    width: u8,
    metrics: &GridMetrics,
) -> Option<Transform> {
    let (min, max) = bounds(commands)?;
    let rect = GlyphSize {
        width: f64::from(max.x - min.x),
        height: f64::from(max.y - min.y),
        x: f64::from(min.x),
        y: f64::from(min.y),
    };
    // Ghostty skips glyphs under a quarter pixel on either axis.
    if rect.width < 0.25 || rect.height < 0.25 {
        return None;
    }
    let mut placed = constraint.constrain(
        GlyphSize {
            y: rect.y + metrics.cell_baseline,
            ..rect
        },
        metrics,
        width,
    );
    // Centre the face in a wider pixel cell, in whole pixels.
    if constraint.size != Size::Stretch && metrics.face_width < metrics.cell_width {
        placed.x += libm::round((metrics.cell_width - metrics.face_width) / 2.0);
    }
    placed.y -= metrics.cell_baseline;
    let sx = placed.width / rect.width;
    let sy = placed.height / rect.height;
    #[allow(clippy::cast_possible_truncation)]
    Some(Transform::new(
        sx as f32,
        0.0,
        0.0,
        sy as f32,
        (placed.x - rect.x * sx) as f32,
        (placed.y - rect.y * sy) as f32,
    ))
}

/// The exact bounding box of an outline (curve extrema, not control points),
/// like `FT_Outline_Get_BBox`; `None` when it has no points.
fn bounds(commands: &[Command]) -> Option<(Point, Point)> {
    let mut extent: Option<(Point, Point)> = None;
    let mut add = |p: Point| {
        let (lo, hi) = extent.get_or_insert((p, p));
        *lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        *hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    };
    let mut current = Point::ZERO;
    let mut start = Point::ZERO;
    for command in commands {
        match *command {
            Command::MoveTo(p) => {
                add(p);
                start = p;
                current = p;
            }
            Command::LineTo(p) => {
                add(p);
                current = p;
            }
            Command::QuadTo(c, p) => {
                for t in [
                    quad_extremum(current.x, c.x, p.x),
                    quad_extremum(current.y, c.y, p.y),
                ]
                .into_iter()
                .flatten()
                {
                    add(quad(current, c, p, t));
                }
                add(p);
                current = p;
            }
            Command::CurveTo(c1, c2, p) => {
                let roots = cubic_extrema(current.x, c1.x, c2.x, p.x)
                    .into_iter()
                    .chain(cubic_extrema(current.y, c1.y, c2.y, p.y));
                for t in roots.flatten() {
                    add(cubic(current, c1, c2, p, t));
                }
                add(p);
                current = p;
            }
            Command::Close => current = start,
        }
    }
    extent
}

fn quad_extremum(a: f32, b: f32, c: f32) -> Option<f32> {
    let denominator = a - 2.0 * b + c;
    if denominator.abs() < f32::EPSILON {
        return None;
    }
    let t = (a - b) / denominator;
    (t > 0.0 && t < 1.0).then_some(t)
}

fn lerp(from: Point, to: Point, t: f32) -> Point {
    Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
}

fn quad(start: Point, control: Point, end: Point, t: f32) -> Point {
    lerp(lerp(start, control, t), lerp(control, end, t), t)
}

/// Parameters in (0, 1) where one axis of a cubic Bezier has a turning point.
fn cubic_extrema(p0: f32, p1: f32, p2: f32, p3: f32) -> [Option<f32>; 2] {
    // Derivative / 3: a t^2 + b t + c.
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let c = p1 - p0;
    let inside = |t: f32| (t > 0.0 && t < 1.0).then_some(t);
    if a.abs() < f32::EPSILON {
        return [
            (b.abs() >= f32::EPSILON).then(|| -c / b).and_then(inside),
            None,
        ];
    }
    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        return [None, None];
    }
    let root = libm::sqrtf(discriminant);
    [
        inside((-b + root) / (2.0 * a)),
        inside((-b - root) / (2.0 * a)),
    ]
}

fn cubic(start: Point, first: Point, second: Point, end: Point, t: f32) -> Point {
    lerp(
        quad(start, first, second, t),
        quad(first, second, end, t),
        t,
    )
}
