pub(super) fn block(cp: u32, x: i32, y: i32, width: i32, height: i32) -> u8 {
    let filled = match cp {
        0x2580 => y < height / 2,
        0x2581..=0x2588 => y >= height - (height * i32::try_from(cp - 0x2580).unwrap_or(0) + 7) / 8,
        0x2589..=0x258f => x < (width * i32::try_from(0x2590 - cp).unwrap_or(0) + 7) / 8,
        0x2590 => x >= width / 2,
        0x2591 => return 64,
        0x2592 => return 128,
        0x2593 => return 191,
        0x2594 => y < (height + 7) / 8,
        0x2595 => x >= width - (width + 7) / 8,
        _ => quadrant(cp, x >= width / 2, y >= height / 2),
    };
    if filled { 255 } else { 0 }
}

fn quadrant(cp: u32, right: bool, bottom: bool) -> bool {
    let bits = match cp {
        0x2596 => 4,
        0x2597 => 8,
        0x2598 => 1,
        0x2599 => 13,
        0x259a => 9,
        0x259b => 7,
        0x259c => 11,
        0x259d => 2,
        0x259e => 6,
        0x259f => 14,
        _ => 0,
    };
    let bit = u8::from(right) + 2 * u8::from(bottom);
    bits & (1 << bit) != 0
}

pub(super) fn sample(cp: u32, x: i32, y: i32, width: i32, height: i32, thickness: i32) -> bool {
    match cp {
        0xe0b0..=0xe0b3 => powerline(cp, x, y, width, height, thickness),
        0x256d..=0x2570 => rounded(cp, x, y, width, height, thickness),
        0x2571 => diagonal(x, y, width, height, thickness, false),
        0x2572 => diagonal(x, y, width, height, thickness, true),
        0x2573 => {
            diagonal(x, y, width, height, thickness, false)
                || diagonal(x, y, width, height, thickness, true)
        }
        _ => false,
    }
}

fn diagonal(x: i32, y: i32, width: i32, height: i32, thickness: i32, falling: bool) -> bool {
    let x = if falling { x } else { width - x };
    (x * height - y * width).abs() <= thickness * height / 2
}

fn powerline(cp: u32, x: i32, y: i32, width: i32, height: i32, thickness: i32) -> bool {
    let x = if cp >= 0xe0b2 { width - x } else { x };
    let distance = (2 * y - height).abs();
    // The first pixel column is a full stem, even at small cells.
    let limit = (width - 8) * (height - distance);
    if cp.is_multiple_of(2) {
        (x - 8).max(0) * height <= limit
    } else {
        ((x - 8) * height - limit).abs() <= thickness * height / 2
    }
}

fn rounded(cp: u32, x: i32, y: i32, width: i32, height: i32, thickness: i32) -> bool {
    // Use exactly the light-line pixel center, including even extents and odd
    // thickness. Reflect direction about that center, never about the cell edge.
    let center_x = (width / 8 - thickness / 8) / 2 * 8 + thickness / 2;
    let center_y = (height / 8 - thickness / 8) / 2 * 8 + thickness / 2;
    let direction_x = if matches!(cp, 0x256e | 0x256f) { -1 } else { 1 };
    let direction_y = if matches!(cp, 0x256f | 0x2570) { -1 } else { 1 };
    let radius = (width.min(height) / 4).max(thickness);
    let cx = center_x + direction_x * radius;
    let cy = center_y + direction_y * radius;
    if direction_x * (x - cx) >= 0 {
        return (y - center_y).abs() * 2 <= thickness;
    }
    if direction_y * (y - cy) >= 0 {
        return (x - center_x).abs() * 2 <= thickness;
    }
    let distance = (x - cx) * (x - cx) + (y - cy) * (y - cy);
    let inner = radius - thickness / 2;
    let outer = radius + thickness / 2;
    distance >= inner * inner && distance <= outer * outer
}

/// A filled isosceles triangle centred in the cell, pointing left, right, up or down
/// (U+23F4..U+23F7). Its side is three quarters of the cell width, capped at half its
/// height, about the size of Segoe UI Symbol's glyph in a terminal cell.
pub(super) fn medium_triangle(cp: u32, x: i32, y: i32, width: i32, height: i32) -> bool {
    let side = (width * 3 / 4).min(height / 2).max(1);
    // Depth along the pointing axis: side * sqrt(3) / 2.
    let depth = (side * 13 / 15).max(1);
    let horizontal = matches!(cp, 0x23f4 | 0x23f5);
    let (along, across, length, extent) = if horizontal {
        (x, y, width, height)
    } else {
        (y, x, height, width)
    };
    let start = (length - depth) / 2;
    let offset = along - start;
    if !(0..=depth).contains(&offset) {
        return false;
    }
    // Distance from the base: the apex is at the far end for right and down.
    let from_base = if matches!(cp, 0x23f5 | 0x23f7) {
        offset
    } else {
        depth - offset
    };
    let half = i64::from(side) * i64::from(depth - from_base) / (2 * i64::from(depth));
    i64::from((2 * across - extent).abs()) <= 2 * half
}
