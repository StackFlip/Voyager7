//! Aliased ("nostalgia") coverage: every pixel of an R8 mask becomes 0 or 255.
//!
//! A pixel is on when its coverage is at least [`ON`]. For hinted outlines that
//! approximates the classic GDI rule of lighting pixels whose centre lies inside
//! the outline. A stroke thinner than a pixel can fall between pixel centres and
//! vanish under that rule alone, so a simple dropout control keeps one pixel of
//! it: along a row or a column, a run of one or two pixels with coverage in
//! `[DROPOUT, ON)`, bounded on both sides by coverage below [`DROPOUT`], lights
//! its brighter pixel (the first on a tie). Across the other axis the pixel may
//! bridge two lit pixels or continue a faint stroke, but not merely stick out of
//! a lit one into empty space. So gaps in thin curves close, while the soft
//! edges of strokes that already have lit pixels, and the long faint runs along
//! a stroke's own direction, stay off.

/// Coverage at or above which a pixel is lit.
pub const ON: u8 = 128;
/// Minimum coverage for a dropout pixel.
pub const DROPOUT: u8 = 48;

/// Threshold a top-to-bottom R8 coverage mask of `width` pixels per row from
/// `source` into `out`. Allocation-free. Only whole rows present in both
/// slices are written.
pub fn alias_mask(source: &[u8], width: usize, out: &mut [u8]) {
    if width == 0 {
        return;
    }
    let height = source.len().min(out.len()) / width;
    let at = |x: usize, y: usize, dx: isize, dy: isize| -> u8 {
        match (x.checked_add_signed(dx), y.checked_add_signed(dy)) {
            (Some(x), Some(y)) if x < width && y < height => {
                source.get(y * width + x).copied().unwrap_or(0)
            }
            _ => 0,
        }
    };
    for y in 0..height {
        for x in 0..width {
            let value = at(x, y, 0, 0);
            let row = |d| at(x, y, d, 0);
            let column = |d| at(x, y, 0, d);
            let lit = value >= ON
                || (value >= DROPOUT
                    && ((dropout(value, row) && !fringe(column))
                        || (dropout(value, column) && !fringe(row))));
            if let Some(pixel) = out.get_mut(y * width + x) {
                *pixel = if lit { 255 } else { 0 };
            }
        }
    }
}

/// Whether a faint `value` is the chosen pixel of a run of at most two faint
/// pixels along one axis; `at(d)` reads the neighbour `d` steps away.
fn dropout(value: u8, at: impl Fn(isize) -> u8) -> bool {
    let faint = |v: u8| (DROPOUT..ON).contains(&v);
    let (before, after) = (at(-1), at(1));
    if before < DROPOUT && after < DROPOUT {
        return true;
    }
    if before < DROPOUT && faint(after) {
        return value >= after && at(2) < DROPOUT;
    }
    if faint(before) && after < DROPOUT {
        return value > before && at(-2) < DROPOUT;
    }
    false
}

/// Whether, across the other axis, the pixel only extends a lit stroke into
/// empty space: the soft side of a stroke's end or corner.
fn fringe(at: impl Fn(isize) -> u8) -> bool {
    let (before, after) = (at(-1), at(1));
    (before >= ON && after < DROPOUT) || (after >= ON && before < DROPOUT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alias(source: &[u8], width: usize) -> alloc::vec::Vec<u8> {
        let mut out = alloc::vec![7; source.len()];
        alias_mask(source, width, &mut out);
        out
    }

    #[test]
    fn threshold_is_binary() {
        // 47 is below the dropout floor; 127 is faint but next to a lit pixel.
        assert_eq!(
            alias(&[0, 47, 0, 127, 128, 200, 255], 7),
            [0, 0, 0, 0, 255, 255, 255]
        );
    }

    #[test]
    fn horizontal_hairline_between_rows_keeps_one_row() {
        // A 0.8px stroke straddling two rows: 40% coverage each, both ends open.
        #[rustfmt::skip]
        let source = [
            0, 0, 0, 0, 0,
            0, 102, 102, 102, 0,
            0, 102, 102, 102, 0,
            0, 0, 0, 0, 0,
        ];
        #[rustfmt::skip]
        let expected = [
            0, 0, 0, 0, 0,
            0, 255, 255, 255, 0,
            0, 0, 0, 0, 0,
            0, 0, 0, 0, 0,
        ];
        assert_eq!(alias(&source, 5), expected);
    }

    #[test]
    fn vertical_hairline_between_columns_keeps_one_column() {
        #[rustfmt::skip]
        let source = [
            0, 90, 110, 0,
            0, 90, 110, 0,
            0, 90, 110, 0,
        ];
        #[rustfmt::skip]
        let expected = [
            0, 0, 255, 0,
            0, 0, 255, 0,
            0, 0, 255, 0,
        ];
        assert_eq!(alias(&source, 4), expected);
    }

    #[test]
    fn faint_isolated_dot_survives() {
        assert_eq!(
            alias(&[0, 10, 0, 10, 90, 10, 0, 10, 0], 3),
            [0, 0, 0, 0, 255, 0, 0, 0, 0]
        );
    }

    #[test]
    fn soft_edges_of_solid_strokes_are_not_thickened() {
        // A stem with soft edges on both sides, and the faint top of a bowl.
        assert_eq!(alias(&[0, 100, 255, 100, 0], 5), [0, 0, 255, 0, 0]);
        #[rustfmt::skip]
        let bowl = [
            0, 60, 100, 60, 0,
            90, 255, 255, 255, 90,
        ];
        #[rustfmt::skip]
        let expected = [
            0, 0, 0, 0, 0,
            0, 255, 255, 255, 0,
        ];
        assert_eq!(alias(&bowl, 5), expected);
    }

    #[test]
    fn gaps_in_thin_strokes_are_bridged() {
        // A thin horizontal stroke whose middle falls between pixel centres.
        #[rustfmt::skip]
        let source = [
            0, 0, 0, 0, 0,
            255, 200, 90, 200, 255,
            0, 30, 40, 30, 0,
        ];
        #[rustfmt::skip]
        let expected = [
            0, 0, 0, 0, 0,
            255, 255, 255, 255, 255,
            0, 0, 0, 0, 0,
        ];
        assert_eq!(alias(&source, 5), expected);
    }

    #[test]
    fn partial_rows_and_zero_width_are_ignored() {
        let mut out = [9; 3];
        alias_mask(&[200, 200, 200], 2, &mut out);
        assert_eq!(out, [255, 255, 9]);
        alias_mask(&[200], 0, &mut out);
        assert_eq!(out, [255, 255, 9]);
    }
}
