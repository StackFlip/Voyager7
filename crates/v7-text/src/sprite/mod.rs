//! Font-independent terminal sprites. Masks are row-major linear coverage.
//! Dimensions are physical pixels (1..=256); scratch belongs to the caller.
//! Curves and diagonals use a fixed 4x4 integer sample grid. No allocation.
mod lines;
mod shapes;

/// Rasterize a supported character into exactly width * height bytes.
/// Unsupported characters clear the mask and return false.
/// # Panics
/// Panics for zero/oversized dimensions or an incorrectly sized output slice.
pub fn rasterize(character: char, width: u16, height: u16, out: &mut [u8]) -> bool {
    assert!(width > 0);
    assert!(height > 0);
    assert!(width <= 256);
    assert!(height <= 256);
    assert_eq!(out.len(), usize::from(width) * usize::from(height));
    out.fill(0);
    let cp = u32::from(character);
    if !matches!(cp, 0x2500..=0x259f | 0xe0b0..=0xe0b3) {
        return false;
    }
    let width = i32::from(width);
    let height = i32::from(height);
    for (index, pixel) in out.iter_mut().enumerate() {
        let x = i32::try_from(index % usize::try_from(width).unwrap_or(1)).unwrap_or(0);
        let y = i32::try_from(index / usize::try_from(width).unwrap_or(1)).unwrap_or(0);
        *pixel = coverage(cp, x, y, width, height);
    }
    true
}

/// Alias a mask from [`rasterize`] into `out` for `v7-nostalgia` (on the base grid).
/// Shades U+2591..U+2593 become 2x2 ordered dither patterns (25, 50 and 75%
/// lit), as on a classic console; other sprites use [`crate::alias::alias_mask`].
/// The pattern restarts in each cell, so odd cell sizes show a seam between
/// adjacent shade cells.
pub fn alias(character: char, mask: &[u8], width: u16, out: &mut [u8]) {
    if !matches!(u32::from(character), 0x2591..=0x2593) {
        crate::alias::alias_mask(mask, usize::from(width), out);
        return;
    }
    let width = usize::from(width).max(1);
    for (index, (pixel, value)) in out.iter_mut().zip(mask).enumerate() {
        let bayer = match (index / width % 2, index % width % 2) {
            (0, 0) => 0,
            (0, _) => 2,
            (_, 0) => 3,
            _ => 1,
        };
        *pixel = if u32::from(*value) * 4 > bayer * 255 + 127 {
            255
        } else {
            0
        };
    }
}

/// Rasterize a character that only a last-resort sprite draws: one the shaper found in
/// no installed or bundled face. Windows 7 has no font with the medium triangles
/// U+23F4..U+23F7 (Claude Code's `⏵⏵ auto mode on`); Linux finds them through
/// fontconfig and Windows 10 in Segoe UI Symbol, so a face wins whenever there is one.
/// Same contract as [`rasterize`].
/// # Panics
/// Panics for zero/oversized dimensions or an incorrectly sized output slice.
pub fn rasterize_fallback(character: char, width: u16, height: u16, out: &mut [u8]) -> bool {
    assert!(width > 0);
    assert!(height > 0);
    assert!(width <= 256);
    assert!(height <= 256);
    assert_eq!(out.len(), usize::from(width) * usize::from(height));
    out.fill(0);
    let cp = u32::from(character);
    if !matches!(cp, 0x23f4..=0x23f7) {
        return false;
    }
    let (width, height) = (i32::from(width), i32::from(height));
    for (index, pixel) in out.iter_mut().enumerate() {
        let x = i32::try_from(index % usize::try_from(width).unwrap_or(1)).unwrap_or(0);
        let y = i32::try_from(index / usize::try_from(width).unwrap_or(1)).unwrap_or(0);
        let mut count = 0_u16;
        for dy in [1, 3, 5, 7] {
            for dx in [1, 3, 5, 7] {
                if shapes::medium_triangle(cp, x * 8 + dx, y * 8 + dy, width * 8, height * 8) {
                    count += 1;
                }
            }
        }
        *pixel = u8::try_from((count * 255 + 8) / 16).unwrap_or(255);
    }
    true
}

fn coverage(cp: u32, x: i32, y: i32, width: i32, height: i32) -> u8 {
    if (0x2580..=0x259f).contains(&cp) {
        return shapes::block(cp, x, y, width, height);
    }
    let thickness = (width / 8).max(1);
    if cp >= 0xe0b0 {
        return sampled(cp, x, y, width, height, thickness);
    }
    if (0x256d..=0x2573).contains(&cp) {
        return sampled(cp, x, y, width, height, thickness);
    }
    let index = usize::try_from(cp - 0x2500).unwrap_or(0);
    assert!(index < lines::LINES.len());
    let arms = lines::LINES.get(index).copied().unwrap_or([0; 4]);
    let mut present = straight(arms, x, y, width, height, thickness);
    if let Some((vertical, count)) = dash(cp) {
        let (position, extent) = if vertical { (y, height) } else { (x, width) };
        // A dash straddles both ends so adjacent cells meet without a seam.
        let phase = position * count % extent;
        present &= phase * 3 < extent * 2 || position == extent - 1;
    }
    if present { 255 } else { 0 }
}

fn dash(cp: u32) -> Option<(bool, i32)> {
    match cp {
        0x2504..=0x2507 => Some((cp >= 0x2506, 3)),
        0x2508..=0x250b => Some((cp >= 0x250a, 4)),
        0x254c..=0x254f => Some((cp >= 0x254e, 2)),
        _ => None,
    }
}

fn band(position: i32, extent: i32, style: u8, thickness: i32) -> bool {
    let size = match style {
        1 => thickness,
        2 => thickness * 2,
        3 => thickness * 3,
        _ => 0,
    };
    let start = (extent - size) / 2;
    let inside = (start..start + size).contains(&position);
    inside && (style != 3 || !(start + thickness..start + 2 * thickness).contains(&position))
}

fn straight(arms: [u8; 4], x: i32, y: i32, width: i32, height: i32, t: i32) -> bool {
    let [left, right, up, down] = arms;
    if arms.iter().all(|style| matches!(style, 0 | 3)) {
        return double_axis(x, y, width, height, t, arms)
            || double_axis(y, x, height, width, t, [up, down, left, right]);
    }

    // Extend arms across the whole perpendicular stroke to join mixed weights.
    let reach_x = if up.max(down) == 3 {
        3 * t
    } else {
        i32::from(up.max(down)) * t
    };
    let reach_y = if left.max(right) == 3 {
        3 * t
    } else {
        i32::from(left.max(right)) * t
    };
    (x < width.midpoint(reach_x) && band(y, height, left, t))
        || (x >= (width - reach_x) / 2 && band(y, height, right, t))
        || (y < height.midpoint(reach_y) && band(x, width, up, t))
        || (y >= (height - reach_y) / 2 && band(x, width, down, t))
}

fn sampled(cp: u32, x: i32, y: i32, width: i32, height: i32, t: i32) -> u8 {
    let mut count = 0_u16;
    for dy in [1, 3, 5, 7] {
        for dx in [1, 3, 5, 7] {
            if shapes::sample(cp, x * 8 + dx, y * 8 + dy, width * 8, height * 8, t * 8) {
                count += 1;
            }
        }
    }
    u8::try_from((count * 255 + 8) / 16).unwrap_or(255)
}

// Connect each rail to the corresponding perpendicular rail, leaving the hollow
// elbow intact. The same construction handles corners, tees and crosses.
fn double_axis(
    along: i32,
    across: i32,
    length: i32,
    extent: i32,
    thickness: i32,
    arms: [u8; 4],
) -> bool {
    let start = (extent - 3 * thickness) / 2;
    let junction = (length - 3 * thickness) / 2;
    for rail in 0..2 {
        let low = start + rail * 2 * thickness;
        if !(low..low + thickness).contains(&across) {
            continue;
        }
        let near = if rail == 0 { arms[2] } else { arms[3] };
        let far = if rail == 0 { arms[3] } else { arms[2] };
        let left_end = if near > 0 {
            junction + thickness
        } else if far > 0 {
            junction + 3 * thickness
        } else {
            length / 2
        };
        let right_start = if near > 0 {
            junction + 2 * thickness
        } else if far > 0 {
            junction
        } else {
            length / 2
        };
        if arms[0] > 0 && along < left_end {
            return true;
        }
        if arms[1] > 0 && along >= right_start {
            return true;
        }
    }
    false
}
