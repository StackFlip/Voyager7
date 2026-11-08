//! The Voyager7 application icon, drawn in code (no external art): a blue rounded
//! tile with a soft top light, a darker rim, a white prompt chevron and a cyan
//! cursor. `cargo xtask icon` writes the multi-size `.ico` that voyager7.exe and
//! the setup embed; a test keeps the committed file identical to this drawing.
//!
//! 32 px and larger are anti-aliased distance fields. 16, 20 and 24 px are
//! pixel-hinted: the chevron is a whole-pixel 45 degree staircase and the cursor
//! sits on whole rows, so Windows 7's small title-bar and list icons stay crisp
//! instead of being blurred downscales.
// Pixel generator over fixed, small icon sizes (<= 256): every index is in range
// and every float-to-channel conversion is clamped to 0..=255 first.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing
)]
use crate::TaskResult;
use std::{fs, path::Path};

pub const PATH: &str = "crates/voyager7/voyager7.ico";
pub const SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
/// Sizes stored as uncompressed 32-bit DIBs, the format every Windows 7 code
/// path reads; larger sizes are PNG-compressed (supported since Vista).
const DIB_MAX: u32 = 32;

const TOP: [f32; 3] = [74.0, 150.0, 232.0];
const BOTTOM: [f32; 3] = [24.0, 80.0, 168.0];
const RIM: [f32; 3] = [18.0, 58.0, 128.0];
const WHITE: [f32; 3] = [255.0, 255.0, 255.0];
const CURSOR: [f32; 3] = [150.0, 218.0, 255.0];

pub fn icon(mut args: impl Iterator<Item = String>) -> TaskResult {
    let bytes = encode();
    fs::write(PATH, &bytes)?;
    println!("{PATH}: {} bytes", bytes.len());
    for size in SIZES {
        let pixels = rgba(size);
        let dib = dib(size, &pixels).len();
        let png = png(size, &pixels).len();
        println!("  {size:>3} px: DIB {dib:>6} bytes, PNG {png:>6} bytes");
    }
    if let Some(directory) = args.next() {
        fs::create_dir_all(&directory)?;
        for size in SIZES {
            let file = Path::new(&directory).join(format!("voyager7-{size}.png"));
            fs::write(file, png(size, &rgba(size)))?;
        }
    }
    Ok(())
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}
fn rounded(x: f32, y: f32, size: f32, radius: f32) -> f32 {
    let q = |v: f32| (v - size / 2.0).abs() - (size / 2.0 - radius);
    let (qx, qy) = (q(x), q(y));
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}
fn segment(x: f32, y: f32, from: (f32, f32), to: (f32, f32)) -> f32 {
    let (px, py, sx, sy) = (x - from.0, y - from.1, to.0 - from.0, to.1 - from.1);
    let along = ((px * sx + py * sy) / (sx * sx + sy * sy)).clamp(0.0, 1.0);
    (px - sx * along).hypot(py - sy * along)
}
/// Chevron and cursor coverage on the whole-pixel grid for small sizes.
fn hinted(size: u32, x: u32, y: u32) -> (f32, f32) {
    let unit = size as f32 / 16.0;
    let height = 2 * (4.0 * unit).round() as u32;
    let thick = (2.0 * unit).round() as u32;
    let left = (size as f32 * 0.25).round() as u32;
    let top = (size - height) / 2;
    let mut chevron = 0.0;
    if (top..top + height).contains(&y) {
        let row = y - top;
        let offset = row.min(height - 1 - row);
        if (left + offset..left + offset + thick).contains(&x) {
            chevron = 1.0;
        }
    }
    let rows = if size < 20 { 1 } else { 2 };
    let start = left + height / 2 + thick;
    let width = (3.5 * unit).round() as u32;
    let cursor =
        (top + height - rows..top + height).contains(&y) && (start..start + width).contains(&x);
    (chevron, if cursor { 1.0 } else { 0.0 })
}
fn smooth(size: f32, x: f32, y: f32) -> (f32, f32) {
    let at = |(u, v): (f32, f32)| (u * size, v * size);
    let stroke = size * 0.045;
    let (top, tip, bottom) = (at((0.27, 0.31)), at((0.47, 0.5)), at((0.27, 0.69)));
    let chevron = segment(x, y, top, tip).min(segment(x, y, tip, bottom)) - stroke;
    let cursor = segment(x, y, at((0.55, 0.69)), at((0.74, 0.69))) - stroke;
    (
        (0.5 - chevron).clamp(0.0, 1.0),
        (0.5 - cursor).clamp(0.0, 1.0),
    )
}
/// Straight (non-premultiplied) RGBA, top row first.
pub fn rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let distance = rounded(px, py, s, s * 0.22);
            let coverage = (0.5 - distance).clamp(0.0, 1.0);
            let depth = py / s;
            let mut color = mix(TOP, BOTTOM, depth);
            color = mix(color, WHITE, (0.5 - depth).max(0.0) * 0.28);
            let rim = (0.5 - distance - (s / 64.0).max(1.0)).clamp(0.0, 1.0);
            color = mix(RIM, color, rim);
            let (chevron, cursor) = if size < 32 {
                hinted(size, x, y)
            } else {
                smooth(s, px, py)
            };
            color = mix(color, WHITE, chevron);
            color = mix(color, CURSOR, cursor);
            out.extend(color.map(|c| (c + 0.5) as u8));
            out.push((coverage * 255.0 + 0.5) as u8);
        }
    }
    out
}
/// The complete `.ico` file.
pub fn encode() -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = SIZES
        .iter()
        .map(|&size| {
            let pixels = rgba(size);
            (
                size,
                if size <= DIB_MAX {
                    dib(size, &pixels)
                } else {
                    png(size, &pixels)
                },
            )
        })
        .collect();
    let mut out = Vec::new();
    out.extend([0, 0, 1, 0]);
    out.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, data) in &images {
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend([side, side, 0, 0]);
        out.extend(1_u16.to_le_bytes());
        out.extend(32_u16.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in images {
        out.extend(data);
    }
    out
}
/// BITMAPINFOHEADER, bottom-up BGRA and the 1-bit AND mask (set where transparent).
fn dib(size: u32, pixels: &[u8]) -> Vec<u8> {
    let stride = (size.div_ceil(32) * 4) as usize;
    let mut out = Vec::new();
    for value in [40, size, size * 2] {
        out.extend(value.to_le_bytes());
    }
    out.extend(1_u16.to_le_bytes());
    out.extend(32_u16.to_le_bytes());
    out.extend(0_u32.to_le_bytes());
    out.extend((size * size * 4 + stride as u32 * size).to_le_bytes());
    out.extend([0; 16]);
    let row = size as usize * 4;
    for line in pixels.chunks(row).rev() {
        for pixel in line.chunks(4) {
            out.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    for line in pixels.chunks(row).rev() {
        let mut mask = vec![0_u8; stride];
        for (x, pixel) in line.chunks(4).enumerate() {
            if pixel[3] == 0 {
                mask[x / 8] |= 0x80 >> (x % 8);
            }
        }
        out.extend(mask);
    }
    out
}
fn crc(bytes: &[u8]) -> u32 {
    let mut crc = !0_u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}
/// A minimal RGBA PNG; each row takes the filter with the smallest absolute sum.
#[allow(clippy::too_many_lines)] // One encoder: filters, chunks and checksum.
pub fn png(size: u32, pixels: &[u8]) -> Vec<u8> {
    let row = size as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * size as usize);
    let zero = vec![0_u8; row];
    for (index, line) in pixels.chunks(row).enumerate() {
        let above = if index == 0 {
            &zero[..]
        } else {
            &pixels[(index - 1) * row..index * row]
        };
        let candidates: Vec<Vec<u8>> = (0..5_u8)
            .map(|kind| {
                (0..row)
                    .map(|i| {
                        let a = if i >= 4 { line[i - 4] } else { 0 };
                        let b = above[i];
                        let c = if i >= 4 { above[i - 4] } else { 0 };
                        let predicted = match kind {
                            0 => 0,
                            1 => a,
                            2 => b,
                            3 => u8::midpoint(a, b),
                            _ => {
                                let p = i16::from(a) + i16::from(b) - i16::from(c);
                                let (pa, pb, pc) = (
                                    (p - i16::from(a)).abs(),
                                    (p - i16::from(b)).abs(),
                                    (p - i16::from(c)).abs(),
                                );
                                if pa <= pb && pa <= pc {
                                    a
                                } else if pb <= pc {
                                    b
                                } else {
                                    c
                                }
                            }
                        };
                        line[i].wrapping_sub(predicted)
                    })
                    .collect()
            })
            .collect();
        let score = |v: &Vec<u8>| {
            v.iter()
                .map(|b| u32::from((*b as i8).unsigned_abs()))
                .sum::<u32>()
        };
        let (kind, best) = candidates
            .iter()
            .enumerate()
            .min_by_key(|(_, v)| score(v))
            .unwrap_or((0, &candidates[0]));
        raw.push(kind as u8);
        raw.extend(best);
    }
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |name: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let mut body = name.to_vec();
        body.extend(data);
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    };
    let mut header = Vec::new();
    header.extend(size.to_be_bytes());
    header.extend(size.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(
        b"IDAT",
        &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 10),
    );
    chunk(b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn committed_icon_matches_the_drawing() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/voyager7/voyager7.ico"
        );
        let committed = std::fs::read(path).expect("run cargo xtask icon");
        assert!(
            committed == super::encode(),
            "voyager7.ico is stale: run cargo xtask icon"
        );
    }
    #[test]
    fn small_sizes_are_hinted_to_whole_pixels() {
        for size in [16, 20, 24] {
            let pixels = super::rgba(size);
            let mut white = 0;
            let mut chevron = 0;
            for y in 0..size {
                for x in 0..size {
                    let at = ((y * size + x) * 4) as usize;
                    if pixels[at..at + 3] == [255, 255, 255] {
                        white += 1;
                    }
                    if super::hinted(size, x, y).0 > 0.5 {
                        chevron += 1;
                    }
                }
            }
            // The chevron is exactly its whole pixels: pure white, no grey fringe.
            assert!(chevron > 0);
            assert_eq!(white, chevron);
        }
    }
}
