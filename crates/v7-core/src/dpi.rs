//! DPI arithmetic for per-monitor scaling (ADR 0019): pixels at 96 DPI to a
//! window's DPI, sizes Windows gave at the system DPI to a window's, and the
//! rectangle a DPI change suggests.

/// `value` pixels at 96 DPI, at `dpi`, rounded to nearest (ties up for
/// positive values, as `MulDiv` does).
#[must_use]
pub fn scale(value: i32, dpi: u16) -> i32 {
    rescale(value, 96, dpi)
}

/// `value` at DPI `from`, at DPI `to`, rounded to nearest: `MulDiv`.
#[must_use]
pub fn rescale(value: i32, from: u16, to: u16) -> i32 {
    if from == to || from == 0 {
        return value;
    }
    let (value, from, to) = (i64::from(value), i64::from(from), i64::from(to));
    let product = value * to;
    let half = from / 2;
    let rounded = if product >= 0 {
        (product + half) / from
    } else {
        (product - half) / from
    };
    i32::try_from(rounded).unwrap_or(if rounded < 0 { i32::MIN } else { i32::MAX })
}

/// Scale a `u32` size from DPI `from` to `to`, at least 1 when it was.
#[must_use]
pub fn rescale_size(value: u32, from: u16, to: u16) -> u32 {
    let scaled = rescale(i32::try_from(value).unwrap_or(i32::MAX), from, to);
    u32::try_from(scaled).unwrap_or(0).max(u32::from(value > 0))
}

/// The window rectangle a move from DPI `old` to `new` suggests, as
/// `WM_DPICHANGED` gives it: the same top-left corner and the same size in
/// logical pixels. `[left, top, right, bottom]`.
#[must_use]
pub fn suggested(rect: [i32; 4], old: u16, new: u16) -> [i32; 4] {
    let [left, top, right, bottom] = rect;
    [
        left,
        top,
        left + rescale(right - left, old, new),
        top + rescale(bottom - top, old, new),
    ]
}

/// The scale a DPI stands for, in percent: 144 is 150.
#[must_use]
pub fn percent(dpi: u16) -> u32 {
    (u32::from(dpi) * 100 + 48) / 96
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_rounds_like_muldiv() {
        assert_eq!(scale(4, 96), 4);
        assert_eq!(scale(4, 120), 5);
        assert_eq!(scale(4, 144), 6);
        assert_eq!(scale(4, 192), 8);
        // 1 px at 125% is 1.25: nearest is 1; at 150% 1.5 rounds up.
        assert_eq!(scale(1, 120), 1);
        assert_eq!(scale(1, 144), 2);
        assert_eq!(scale(-3, 144), -5);
        assert_eq!(scale(0, 192), 0);
    }

    #[test]
    fn rescale_moves_between_dpis() {
        // A 15 px message font (Segoe UI 9 at 120 DPI system) on a 192 window.
        assert_eq!(rescale(-15, 120, 192), -24);
        assert_eq!(rescale(-12, 96, 144), -18);
        assert_eq!(rescale(30, 144, 96), 20);
        assert_eq!(rescale(7, 96, 96), 7);
        assert_eq!(rescale(7, 0, 96), 7);
        assert_eq!(rescale(i32::MAX, 96, 960), i32::MAX);
    }

    #[test]
    fn sizes_keep_at_least_one_pixel() {
        assert_eq!(rescale_size(1, 192, 96), 1);
        assert_eq!(rescale_size(0, 96, 192), 0);
        assert_eq!(rescale_size(800, 96, 144), 1200);
    }

    #[test]
    fn suggested_keeps_corner_and_logical_size() {
        assert_eq!(
            suggested([100, 50, 900, 650], 96, 144),
            [100, 50, 1300, 950]
        );
        assert_eq!(
            suggested([100, 50, 1300, 950], 144, 96),
            [100, 50, 900, 650]
        );
        // Round trips through 125% stay within a pixel.
        let there = suggested([0, 0, 803, 611], 96, 120);
        let back = suggested(there, 120, 96);
        assert!((back[2] - 803).abs() <= 1 && (back[3] - 611).abs() <= 1);
    }

    #[test]
    fn percent_names_the_scale() {
        assert_eq!(percent(96), 100);
        assert_eq!(percent(120), 125);
        assert_eq!(percent(144), 150);
        assert_eq!(percent(168), 175);
        assert_eq!(percent(192), 200);
    }
}
