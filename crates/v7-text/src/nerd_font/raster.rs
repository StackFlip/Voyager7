//! Drawing a glyph under a [`Constraint`]: Ghostty's `FreeType` path
//! (`src/font/face/freetype.zig`, `renderGlyph`) on swash's own outline
//! renderer, so no second rasterizer is linked.
use super::{Constraint, GlyphSize, GridMetrics, Size};
use crate::{Bitmap, BitmapFormat, Engine, Glyph};
use cosmic_text::CacheKeyFlags;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Angle, Format, Point, Transform, Verb};

/// swash's scaler state for constrained glyphs, kept across calls.
pub(crate) struct Scale(ScaleContext);

impl Scale {
    pub(crate) fn new() -> Self {
        Self(ScaleContext::new())
    }
}

impl core::fmt::Debug for Scale {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.pad("Scale { .. }")
    }
}

impl Engine {
    /// Rasterize `glyph` resized and aligned by `constraint` within `width`
    /// cells of `metrics`. Unlike [`Engine::rasterize`], the placement is
    /// relative to the cell's pen origin (its left edge on the baseline): the
    /// shaped x position and offsets do not apply. Outlines are unhinted, as in
    /// Ghostty, since hinting does not survive the resize. Results are not
    /// cached here; the Renderer caches its atlas entries.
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
        out.data.clear();
        out.left = 0;
        out.top = 0;
        out.width = 0;
        out.height = 0;
        out.format = BitmapFormat::Alpha;
        let weight = glyph.0.font_weight;
        let Some(font) = self.fonts.get_font(glyph.font_id(), weight) else {
            return false;
        };
        let face = font.as_swash();
        let mut builder = self.scale.0.builder(face).size(size_px).hint(false);
        let tag = swash::Tag::from_be_bytes(*b"wght");
        if let Some(axis) = face.variations().find_by_tag(tag) {
            let value = f32::from(weight.0).clamp(axis.min_value(), axis.max_value());
            builder =
                builder.normalized_coords(face.variations().normalized_coords([(tag, value)]));
        }
        let mut scaler = builder.build();
        let Some(mut outline) = scaler.scale_outline(glyph.glyph_id()) else {
            return false;
        };
        // cosmic-text's synthetic italic, applied before measuring.
        let skew = glyph
            .0
            .cache_key_flags
            .contains(CacheKeyFlags::FAKE_ITALIC)
            .then(|| Transform::skew(Angle::from_degrees(14.0), Angle::from_degrees(0.0)));
        if let Some(skew) = &skew {
            outline.transform(skew);
        }
        let Some(transform) = place(
            outline.points(),
            outline.verbs(),
            constraint,
            width,
            metrics,
        ) else {
            return true;
        };
        let transform = skew.map_or(transform, |skew| skew.then(&transform));
        let Some(image) = Render::new(&[Source::Outline])
            .format(Format::Alpha)
            .transform(Some(transform))
            .render(&mut scaler, glyph.glyph_id())
        else {
            return false;
        };
        assert!(
            image.data.len() <= out.limit as usize,
            "constrained glyph exceeds the bitmap cap"
        );
        out.data.extend_from_slice(&image.data);
        out.left = image.placement.left;
        out.top = image.placement.top;
        out.width = image.placement.width;
        out.height = image.placement.height;
        true
    }
}

/// The outline transform that moves an outline (pixels, y up from the
/// baseline) to their constrained box, or `None` for a blank outline.
fn place(
    points: &[Point],
    verbs: &[Verb],
    constraint: &Constraint,
    width: u8,
    metrics: &GridMetrics,
) -> Option<Transform> {
    let (min, max) = bounds(points, verbs)?;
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
fn bounds(points: &[Point], verbs: &[Verb]) -> Option<(Point, Point)> {
    let mut extent: Option<(Point, Point)> = None;
    let mut add = |p: Point| {
        let (lo, hi) = extent.get_or_insert((p, p));
        *lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
        *hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
    };
    let mut points = points.iter().copied();
    let mut current = Point::ZERO;
    let mut start = Point::ZERO;
    for verb in verbs {
        match verb {
            Verb::MoveTo => {
                let p = points.next()?;
                add(p);
                start = p;
                current = p;
            }
            Verb::LineTo => {
                let p = points.next()?;
                add(p);
                current = p;
            }
            Verb::QuadTo => {
                let (c, p) = (points.next()?, points.next()?);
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
            Verb::CurveTo => {
                let (c1, c2, p) = (points.next()?, points.next()?, points.next()?);
                let roots = cubic_extrema(current.x, c1.x, c2.x, p.x)
                    .into_iter()
                    .chain(cubic_extrema(current.y, c1.y, c2.y, p.y));
                for t in roots.flatten() {
                    add(cubic(current, c1, c2, p, t));
                }
                add(p);
                current = p;
            }
            Verb::Close => current = start,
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
