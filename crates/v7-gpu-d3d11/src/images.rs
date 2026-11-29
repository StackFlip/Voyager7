//! Kitty image quads and texture pixels (ADR 0016), free of Direct3D so the
//! arithmetic is tested on every host.
use alloc::vec::Vec;

/// A destination rectangle in pixels (left, top, right, bottom) clipped to
/// `clip`, and the matching texture coordinates (left, top, right, bottom)
/// of `source` (x, y, width, height) in an image of `image` (width, height).
/// None when nothing is left to draw.
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    reason = "Pixel coordinates and image sides stay far below 2^24, exact in f32."
)]
pub fn place(
    destination: [i32; 4],
    source: [u32; 4],
    image: [u32; 2],
    clip: [i32; 4],
) -> Option<([i32; 4], [f32; 4])> {
    let [left, top, right, bottom] = destination;
    let [x, y, width, height] = source.map(|v| v as f32);
    let [image_width, image_height] = image.map(|v| v as f32);
    if right <= left || bottom <= top || image_width <= 0.0 || image_height <= 0.0 {
        return None;
    }
    let clipped = [
        left.max(clip[0]),
        top.max(clip[1]),
        right.min(clip[2]),
        bottom.min(clip[3]),
    ];
    if clipped[2] <= clipped[0] || clipped[3] <= clipped[1] {
        return None;
    }
    // Where each clipped edge falls in the source rectangle, 0..1.
    let span = |edge: i32, start: i32, end: i32| (edge - start) as f32 / (end - start) as f32;
    let uv = [
        (x + width * span(clipped[0], left, right)) / image_width,
        (y + height * span(clipped[1], top, bottom)) / image_height,
        (x + width * span(clipped[2], left, right)) / image_width,
        (y + height * span(clipped[3], top, bottom)) / image_height,
    ];
    Some((clipped, uv))
}

/// Stored pixels as premultiplied RGBA8, the texture format. `bytes` is the
/// stored bytes per pixel: 4 RGBA, 3 RGB, 2 gray and alpha, 1 gray.
/// Images with a side over `max_side` are reduced by the smallest integer
/// factor that fits, sampling the top-left pixel of each block.
/// Returns the texture's width, height and pixels.
#[must_use]
pub fn texture(
    pixels: &[u8],
    bytes: usize,
    [width, height]: [u32; 2],
    max_side: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    if width == 0 || height == 0 || max_side == 0 || !(1..=4).contains(&bytes) {
        return None;
    }
    let factor = width.max(height).div_ceil(max_side).max(1);
    let (out_width, out_height) = (width.div_ceil(factor), height.div_ceil(factor));
    let row = usize::try_from(width).ok()? * bytes;
    if pixels.len() != row * usize::try_from(height).ok()? {
        return None;
    }
    let mut out = Vec::new();
    let len = usize::try_from(u64::from(out_width) * u64::from(out_height) * 4).ok()?;
    out.try_reserve_exact(len).ok()?;
    let step = usize::try_from(factor).ok()?;
    for y in (0..usize::try_from(height).ok()?).step_by(step) {
        let line = pixels.get(y * row..(y + 1) * row)?;
        for pixel in line.chunks_exact(bytes).step_by(step) {
            let [r, g, b, a] = match *pixel {
                [r, g, b, a] => [r, g, b, a],
                [r, g, b] => [r, g, b, 255],
                [v, a] => [v, v, v, a],
                [v] => [v, v, v, 255],
                _ => return None,
            };
            let scale =
                |c: u8| u8::try_from((u16::from(c) * u16::from(a) + 127) / 255).unwrap_or(u8::MAX);
            out.extend_from_slice(&[scale(r), scale(g), scale(b), a]);
        }
    }
    (out.len() == len).then_some((out_width, out_height, out))
}

#[cfg(test)]
#[allow(
    clippy::float_cmp,
    reason = "These coordinates are exact binary fractions."
)]
mod tests {
    use super::{place, texture};
    use alloc::vec::Vec;

    #[test]
    fn unclipped_quads_map_their_source_exactly() {
        let (rect, uv) = place([10, 20, 40, 60], [0, 0, 3, 2], [3, 2], [0, 0, 100, 100]).unwrap();
        assert_eq!(rect, [10, 20, 40, 60]);
        assert_eq!(uv, [0.0, 0.0, 1.0, 1.0]);
        let (_, uv) = place([0, 0, 2, 1], [1, 1, 2, 1], [4, 2], [0, 0, 9, 9]).unwrap();
        assert_eq!(uv, [0.25, 0.5, 0.75, 1.0]);
    }

    #[test]
    fn clipping_cuts_the_source_with_the_rectangle() {
        // An image scrolled half above the grid shows its bottom half.
        let (rect, uv) = place(
            [0, -50, 100, 50],
            [0, 0, 200, 100],
            [200, 100],
            [0, 0, 80, 40],
        )
        .unwrap();
        assert_eq!(rect, [0, 0, 80, 40]);
        assert_eq!(uv, [0.0, 0.5, 0.8, 0.9]);
        assert!(place([0, -50, 100, -1], [0, 0, 1, 1], [1, 1], [0, 0, 80, 40]).is_none());
        assert!(place([5, 5, 5, 9], [0, 0, 1, 1], [1, 1], [0, 0, 80, 40]).is_none());
    }

    #[test]
    fn textures_are_premultiplied_rgba() {
        let rgba = [255, 128, 0, 128, 10, 20, 30, 0];
        assert_eq!(
            texture(&rgba, 4, [2, 1], 8).unwrap().2,
            [128, 64, 0, 128, 0, 0, 0, 0]
        );
        assert_eq!(texture(&[1, 2, 3], 3, [1, 1], 8).unwrap().2, [1, 2, 3, 255]);
        assert_eq!(
            texture(&[200, 51], 2, [1, 1], 8).unwrap().2,
            [40, 40, 40, 51]
        );
        assert_eq!(texture(&[9], 1, [1, 1], 8).unwrap().2, [9, 9, 9, 255]);
        assert!(
            texture(&[9, 9], 1, [1, 1], 8).is_none(),
            "length must match"
        );
    }

    #[test]
    fn oversized_images_shrink_by_an_integer_factor() {
        // 5x3 gray, max side 2: factor 3 keeps columns 0 and 3 of row 0.
        let gray: Vec<u8> = (0..15).collect();
        let (w, h, pixels) = texture(&gray, 1, [5, 3], 2).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(pixels, [0, 0, 0, 255, 3, 3, 3, 255]);
    }
}
