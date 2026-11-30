//! The administrator shield, drawn in code (docs/history/w68-2026-11-09.txt).
//!
//! One shape serves every chrome: the Windows 10/11 tab row draws its outline
//! in the tab text colour, the Windows 7 strip and title bar fill it in blue and
//! gold quarters inside a dark outline (the Windows 7 UAC look, our own
//! drawing). The shape: a top edge that rises to a shallow arch, straight
//! sides down to half the height, then a cosine taper to a one-stroke tip.
//! Coverage is 4 x 4 supersampled per pixel, so the sides and top stay crisp on
//! whole pixels and only the arch and taper are anti-aliased.

/// `TOKEN_ELEVATION_TYPE`: `TokenElevationTypeFull`.
pub const FULL: u32 = 2;

/// Whether the process shows the shield, from its token's elevation type.
///
/// Only the elevated half of a split (UAC) token does: then this window has
/// rights the user's other windows lack, which is what the shield says. With
/// UAC off, for the built-in Administrator account and for services the token
/// is not split (`TokenElevationTypeDefault`): every program runs with the
/// same rights, so a shield would be on all the time and mean nothing there.
/// Windows Terminal draws the same line. A limited token shows nothing.
#[must_use]
pub const fn shows(elevation_type: u32) -> bool {
    elevation_type == FULL
}

/// The glyph box for a base size at 96 DPI: `(width, height, stroke)` in
/// physical pixels. The width keeps the tip on whole stroke columns (odd at a
/// one-pixel stroke), so it never blurs across two.
#[must_use]
pub fn size(base: (i32, i32), dpi: u16) -> (i32, i32, i32) {
    let px = |v: i32| (v * i32::from(dpi) + 48) / 96;
    let stroke = px(1).max(1);
    let mut width = px(base.0);
    if (width - stroke) % 2 != 0 {
        width += 1;
    }
    (width, px(base.1), stroke)
}

/// Coverage of one pixel: the outline ring and the inner fill per quarter
/// (top left, top right, bottom left, bottom right), each 0..=1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pixel {
    pub outline: f32,
    pub quarters: [f32; 4],
}
impl Pixel {
    /// Total coverage of the shield (outline and fill).
    #[must_use]
    pub fn total(self) -> f32 {
        self.outline + self.quarters.iter().sum::<f32>()
    }
}

#[inline(never)] // One copy for both shapes; size over speed for a few hundred calls.
fn inside(x: f32, y: f32, [left, top, right, bottom]: [f32; 4], rise: f32) -> bool {
    let half = (right - left) * 0.5;
    let dx = libm::fabsf(x - (left + right) * 0.5);
    if half <= 0.0 || dx > half {
        return false;
    }
    let t = dx / half;
    if y < top + rise * t * t || y > bottom {
        return false;
    }
    let shoulder = top + (bottom - top) * 0.5;
    if y <= shoulder {
        return true;
    }
    dx <= half * libm::cosf((y - shoulder) / (bottom - shoulder) * core::f32::consts::FRAC_PI_2)
}

/// Coverage of pixel (`x`, `y`) of a `width` x `height` shield with `stroke`.
#[must_use]
#[allow(clippy::cast_precision_loss)] // Glyph boxes are a few dozen pixels.
#[inline(never)] // Called per pixel from three renderers; one copy keeps the binary small.
pub fn pixel(x: i32, y: i32, width: i32, height: i32, stroke: i32) -> Pixel {
    let (wide, tall, line) = (width as f32, height as f32, stroke as f32);
    let rise = (tall / 8.0).max(1.0);
    let outer = [0.0, 0.0, wide, tall];
    let inner = [line, line, wide - line, tall - line * 1.6];
    let (split_x, split_y) = ((width / 2) as f32, (height / 2) as f32);
    let mut out = Pixel::default();
    for sy in 0..4 {
        for sx in 0..4 {
            let px = x as f32 + (sx as f32 + 0.5) * 0.25;
            let py = y as f32 + (sy as f32 + 0.5) * 0.25;
            if !inside(px, py, outer, rise) {
                continue;
            }
            if inside(px, py, inner, rise) {
                let quarter = usize::from(px >= split_x) + 2 * usize::from(py >= split_y);
                if let Some(cover) = out.quarters.get_mut(quarter) {
                    *cover += 1.0 / 16.0;
                }
            } else {
                out.outline += 1.0 / 16.0;
            }
        }
    }
    out
}

/// Whole rows to move an outline shield down from its box centre so that its
/// ink, not its box, sits on a centre line (docs/history/w71-2026-11-09.txt).
///
/// The outline is top-heavy: a full-width top edge and straight shoulders over
/// a taper to a one-stroke tip. Its coverage-weighted centre lies above the box
/// centre (0.58 px for the 11 x 12 glyph at 96 DPI), so a box-centred shield
/// reads high next to symmetric glyphs. The drop is that distance rounded to
/// whole rows; at 96 DPI it is 1, which puts the flat top on the same row as
/// the maximize and close boxes and lets the point overshoot below, as pointed
/// letters overshoot the baseline.
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // Glyph rows.
pub fn optical_drop(width: i32, height: i32, stroke: i32) -> i32 {
    let (mut mass, mut moment) = (0.0_f32, 0.0_f32);
    for y in 0..height {
        for x in 0..width {
            let ink = pixel(x, y, width, height, stroke).outline;
            mass += ink;
            moment += ink * (y as f32 + 0.5);
        }
    }
    if mass <= 0.0 {
        return 0;
    }
    libm::roundf(height as f32 * 0.5 - moment / mass) as i32
}

/// Windows 7 colours (our own values, after the system's UAC shield): blue
/// top left and bottom right, gold top right and bottom left, each shading
/// down the shield, a dark slate outline and a white gloss on the upper part.
const BLUE: [[u8; 3]; 2] = [[96, 156, 232], [24, 76, 170]];
const GOLD: [[u8; 3]; 2] = [[255, 230, 120], [226, 162, 20]];
const EDGE: [u8; 3] = [40, 52, 84];

/// Premultiplied RGBA (0..=1) of pixel row `y` of the Windows 7 shield. The
/// quarter and outline coverages come from disjoint subsamples, so their
/// colours add.
#[must_use]
#[allow(clippy::cast_precision_loss)] // Glyph rows.
#[inline(never)] // Called per pixel from three renderers; one copy keeps the binary small.
pub fn colour(pixel: Pixel, y: i32, height: i32) -> [f32; 4] {
    let along = y as f32 / (height - 1).max(1) as f32;
    let gloss = (0.38 * (1.0 - y as f32 / (height as f32 * 0.45))).max(0.0);
    let shade = |[top, bottom]: [[u8; 3]; 2]| -> [f32; 3] {
        let mut out = [0.0; 3];
        for ((channel, from), to) in out.iter_mut().zip(top).zip(bottom) {
            let (from, to) = (f32::from(from), f32::from(to));
            let value = from + (to - from) * along;
            *channel = (value + (255.0 - value) * gloss) / 255.0;
        }
        out
    };
    let (blue, gold) = (shade(BLUE), shade(GOLD));
    let [top_left, top_right, bottom_left, bottom_right] = pixel.quarters;
    let rgb = blue.iter().zip(gold).zip(EDGE).map(|((blue, gold), edge)| {
        blue * (top_left + bottom_right)
            + gold * (top_right + bottom_left)
            + f32::from(edge) / 255.0 * pixel.outline
    });
    let mut out = [0.0, 0.0, 0.0, pixel.total().min(1.0)];
    for (channel, value) in out.iter_mut().zip(rgb) {
        *channel = value;
    }
    out
}
/// Premultiplied RGBA of the High Contrast shield: the outline and the top
/// left and bottom right quarters in one system colour, the others open.
#[must_use]
#[inline(never)] // Called per pixel from three renderers; one copy keeps the binary small.
pub fn contrast(p: Pixel, color: [u8; 3]) -> [f32; 4] {
    let [tl, _, _, br] = p.quarters;
    let alpha = (p.outline + tl + br).min(1.0);
    [
        f32::from(color[0]) / 255.0 * alpha,
        f32::from(color[1]) / 255.0 * alpha,
        f32::from(color[2]) / 255.0 * alpha,
        alpha,
    ]
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use super::{pixel, shows, size};
    #[test]
    fn only_a_split_elevated_token_shows_the_shield() {
        assert!(shows(2)); // TokenElevationTypeFull
        assert!(!shows(1)); // Default: UAC off, built-in Administrator, services
        assert!(!shows(3)); // Limited
        assert!(!shows(0)); // query failed
    }
    #[test]
    fn sizes_keep_the_tip_on_whole_columns() {
        assert_eq!(size((11, 12), 96), (11, 12, 1));
        assert_eq!(size((13, 15), 96), (13, 15, 1));
        for dpi in [96, 120, 144, 168, 192, 288] {
            let (wide, tall, line) = size((11, 12), dpi);
            assert_eq!((wide - line) % 2, 0, "{dpi}");
            assert!(tall >= 12 && line >= 1);
        }
    }
    #[test]
    fn sides_and_top_are_crisp_and_the_tip_is_one_column() {
        let (wide, tall, line) = size((11, 12), 96);
        // Straight sides: full outline coverage in the first and last columns.
        for y in 3..6 {
            assert!((pixel(0, y, wide, tall, line).outline - 1.0).abs() < 1e-6);
            assert!((pixel(wide - 1, y, wide, tall, line).outline - 1.0).abs() < 1e-6);
            assert!(pixel(wide / 2, y, wide, tall, line).outline < 1e-6);
        }
        // The arch peaks at the centre column's first row.
        assert!(pixel(wide / 2, 0, wide, tall, line).total() > 0.7);
        assert!(pixel(0, 0, wide, tall, line).total() < 0.3);
        // The tip: the bottom row is lit only around the centre column.
        let tip: alloc::vec::Vec<i32> = (0..wide)
            .filter(|&x| pixel(x, tall - 1, wide, tall, line).total() > 0.1)
            .collect();
        assert!(
            !tip.is_empty() && tip.iter().all(|&x| (x - wide / 2).abs() <= 1),
            "{tip:?}"
        );
        // Symmetric left to right.
        for y in 0..tall {
            for x in 0..wide {
                let one = pixel(x, y, wide, tall, line).total();
                let two = pixel(wide - 1 - x, y, wide, tall, line).total();
                assert!((one - two).abs() < 0.13, "{x},{y}: {one} {two}");
            }
        }
    }
    #[test]
    fn the_outline_sits_one_row_low_for_its_top_heavy_ink() {
        use super::optical_drop;
        // 96 DPI: ink centre 0.58 px above the box centre, so one row down.
        let (wide, tall, line) = size((11, 12), 96);
        assert_eq!(optical_drop(wide, tall, line), 1);
        for dpi in [120, 144, 168, 192, 288] {
            let (wide, tall, line) = size((11, 12), dpi);
            let drop = optical_drop(wide, tall, line);
            // Always down (top-heavy), never more than a tenth of the glyph.
            assert!(drop >= 1 && drop <= tall / 10 + 1, "{dpi}: {drop}");
        }
        assert_eq!(optical_drop(0, 0, 1), 0);
    }
    #[test]
    fn quarters_split_the_fill() {
        let (wide, tall, line) = size((13, 15), 96);
        let one = pixel(3, 4, wide, tall, line);
        let two = pixel(wide - 4, 4, wide, tall, line);
        let three = pixel(4, tall / 2 + 1, wide, tall, line);
        let four = pixel(wide - 4, tall / 2 + 1, wide, tall, line);
        assert!(one.quarters[0] > 0.9 && two.quarters[1] > 0.9);
        assert!(three.quarters[2] > 0.9 && four.quarters[3] > 0.9);
        assert!(pixel(-1, 4, wide, tall, line).total() < 1e-6);
    }
    #[test]
    fn colours_are_premultiplied_and_opaque_inside() {
        use super::{colour, contrast};
        let (wide, tall, line) = size((13, 15), 96);
        let inner = pixel(3, 9, wide, tall, line);
        let rgba = colour(inner, 9, tall);
        assert!((rgba[3] - 1.0).abs() < 1e-6 && rgba[..3].iter().all(|v| *v <= rgba[3] + 1e-6));
        // Bottom-left quarter is gold: red above blue.
        assert!(rgba[0] > rgba[2]);
        let none = colour(pixel(0, 0, wide, tall, line), 0, tall);
        assert!(none.iter().all(|v| *v <= 1.0));
        let hc = contrast(pixel(wide - 4, 4, wide, tall, line), [255, 255, 255]);
        assert!(hc[3] < 1e-6, "top-right quarter stays open");
        let hc = contrast(pixel(3, 4, wide, tall, line), [255, 255, 0]);
        assert!((hc[3] - 1.0).abs() < 1e-6 && hc[2] < 1e-6);
    }
}
