//! PNG to straight-alpha RGBA8 for kitty graphics (`f=100`). Own decoder on
//! the `miniz_oxide` inflater the binary already links (ADR 0016).
//!
//! Every colour type and bit depth of PNG 1.2, `PLTE` and `tRNS`, the five
//! filters and Adam7. Other ancillary chunks (gamma, colour profiles, text,
//! APNG frames) are ignored, as Wuffs ignores them by default. CRCs are not
//! checked; zlib's Adler-32 is.
use alloc::vec::Vec;

/// Kitty's and libghostty's largest image side.
pub const MAX_SIDE: u32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not a PNG, or a chunk or header out of specification.
    Invalid,
    /// Wider or taller than `MAX_SIDE`, or larger than the caller's limit.
    TooLarge,
    /// The compressed pixel stream is damaged or too short.
    Data,
}

#[derive(Debug)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, rows top to bottom.
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
struct Header {
    width: usize,
    height: usize,
    depth: u8,
    color: u8,
    interlaced: bool,
}
impl Header {
    fn parse(body: &[u8]) -> Result<Self, Error> {
        let &[
            w0,
            w1,
            w2,
            w3,
            h0,
            h1,
            h2,
            h3,
            depth,
            color,
            method,
            filter,
            interlace,
        ] = body
        else {
            return Err(Error::Invalid);
        };
        let width = u32::from_be_bytes([w0, w1, w2, w3]);
        let height = u32::from_be_bytes([h0, h1, h2, h3]);
        let depth_ok = match color {
            0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
            3 => matches!(depth, 1 | 2 | 4 | 8),
            2 | 4 | 6 => matches!(depth, 8 | 16),
            _ => false,
        };
        if !depth_ok || method != 0 || filter != 0 || interlace > 1 || width == 0 || height == 0 {
            return Err(Error::Invalid);
        }
        if width > MAX_SIDE || height > MAX_SIDE {
            return Err(Error::TooLarge);
        }
        Ok(Self {
            width: usize::try_from(width).map_err(|_| Error::TooLarge)?,
            height: usize::try_from(height).map_err(|_| Error::TooLarge)?,
            depth,
            color,
            interlaced: interlace == 1,
        })
    }
    fn channels(self) -> usize {
        match self.color {
            2 => 3,
            4 => 2,
            6 => 4,
            _ => 1,
        }
    }
    /// Bytes per complete pixel for filtering (at least one).
    fn filter_bytes(self) -> usize {
        (self.channels() * usize::from(self.depth)).div_ceil(8)
    }
    fn row_bytes(self, width: usize) -> usize {
        (width * self.channels() * usize::from(self.depth)).div_ceil(8)
    }
    /// The passes as (x start, y start, x step, y step, width, rows).
    fn passes(self) -> impl Iterator<Item = [usize; 6]> {
        let all: &[[usize; 4]] = if self.interlaced {
            &ADAM7
        } else {
            &[[0, 0, 1, 1]]
        };
        all.iter().filter_map(move |&[x0, y0, dx, dy]| {
            let width = self.width.saturating_sub(x0).div_ceil(dx);
            let rows = self.height.saturating_sub(y0).div_ceil(dy);
            (width > 0 && rows > 0).then_some([x0, y0, dx, dy, width, rows])
        })
    }
}

/// Adam7: x start, y start, x step, y step.
const ADAM7: [[usize; 4]; 7] = [
    [0, 0, 8, 8],
    [4, 0, 8, 8],
    [0, 4, 4, 8],
    [2, 0, 4, 4],
    [0, 2, 2, 4],
    [1, 0, 2, 2],
    [0, 1, 1, 2],
];

/// What the chunks before `IEND` say.
#[derive(Debug, Default)]
struct Chunks {
    header: Option<Header>,
    /// RGBA, alpha from `tRNS`.
    palette: Vec<[u8; 4]>,
    /// The `tRNS` colour key of gray and RGB images.
    key: Option<[u16; 3]>,
    compressed: Vec<u8>,
}
impl Chunks {
    fn read(data: &[u8]) -> Result<Self, Error> {
        let mut rest = data
            .strip_prefix(b"\x89PNG\r\n\x1a\n")
            .ok_or(Error::Invalid)?;
        let mut chunks = Self::default();
        // Every chunk consumes at least 12 bytes, so this ends.
        while let Some((length, tail)) = rest.split_first_chunk::<4>() {
            let length =
                usize::try_from(u32::from_be_bytes(*length)).map_err(|_| Error::Invalid)?;
            let (kind, tail) = tail.split_first_chunk::<4>().ok_or(Error::Invalid)?;
            if tail.len() < length.saturating_add(4) {
                return Err(Error::Invalid);
            }
            let (body, tail) = tail.split_at(length);
            rest = tail.get(4..).ok_or(Error::Invalid)?;
            if kind == b"IEND" {
                break;
            }
            chunks.chunk(*kind, body)?;
        }
        Ok(chunks)
    }
    fn chunk(&mut self, kind: [u8; 4], body: &[u8]) -> Result<(), Error> {
        match &kind {
            b"IHDR" if self.header.is_none() => self.header = Some(Header::parse(body)?),
            b"IHDR" => return Err(Error::Invalid),
            b"PLTE" => {
                if !body.len().is_multiple_of(3) || body.len() > 768 {
                    return Err(Error::Invalid);
                }
                self.palette = body
                    .chunks_exact(3)
                    .map(|c| [c.first(), c.get(1), c.get(2)].map(|v| v.copied().unwrap_or(0)))
                    .map(|[r, g, b]| [r, g, b, 255])
                    .collect();
            }
            b"tRNS" => self.transparency(body)?,
            b"IDAT" => self.compressed.extend_from_slice(body),
            _ => {}
        }
        Ok(())
    }
    fn transparency(&mut self, body: &[u8]) -> Result<(), Error> {
        let header = self.header.ok_or(Error::Invalid)?;
        let word = |at: usize| {
            body.get(at..at + 2).map(|w| {
                u16::from_be_bytes([
                    w.first().copied().unwrap_or(0),
                    w.get(1).copied().unwrap_or(0),
                ])
            })
        };
        match (header.color, body.len()) {
            (0, 2) => self.key = word(0).map(|v| [v; 3]),
            (2, 6) => {
                self.key = word(0)
                    .zip(word(2))
                    .zip(word(4))
                    .map(|((r, g), b)| [r, g, b]);
            }
            (3, _) => {
                for (entry, alpha) in self.palette.iter_mut().zip(body) {
                    if let Some(a) = entry.get_mut(3) {
                        *a = *alpha;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Decode `data`. `limit` bounds the RGBA output in bytes.
/// # Errors
/// Returns why the image cannot be shown.
pub fn decode(data: &[u8], limit: usize) -> Result<Image, Error> {
    let chunks = Chunks::read(data)?;
    let header = chunks.header.ok_or(Error::Invalid)?;
    if header.color == 3 && chunks.palette.is_empty() {
        return Err(Error::Invalid);
    }
    let output = header
        .width
        .checked_mul(header.height)
        .and_then(|n| n.checked_mul(4))
        .ok_or(Error::TooLarge)?;
    if output > limit {
        return Err(Error::TooLarge);
    }
    // The exact length of the filtered stream, so inflating stops there.
    let raw_len = header
        .passes()
        .map(|p| p[5] * (1 + header.row_bytes(p[4])))
        .sum();
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&chunks.compressed, raw_len)
        .map_err(|_| Error::Data)?;
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(output)
        .map_err(|_| Error::TooLarge)?;
    rgba.resize(output, 0);
    let mut rest = raw.as_slice();
    for pass in header.passes() {
        rest = expand_pass(header, &chunks, pass, rest, &mut rgba)?;
    }
    Ok(Image {
        width: u32::try_from(header.width).map_err(|_| Error::TooLarge)?,
        height: u32::try_from(header.height).map_err(|_| Error::TooLarge)?,
        rgba,
    })
}

/// Unfilter one pass's rows from `raw` into `rgba`; returns what follows.
fn expand_pass<'a>(
    header: Header,
    chunks: &Chunks,
    [x0, y0, dx, dy, width, rows]: [usize; 6],
    mut raw: &'a [u8],
    rgba: &mut [u8],
) -> Result<&'a [u8], Error> {
    let stride = header.row_bytes(width);
    let bpp = header.filter_bytes();
    let mut previous = alloc::vec![0; stride];
    let mut current = alloc::vec![0; stride];
    for row in 0..rows {
        let (&filter, tail) = raw.split_first().ok_or(Error::Data)?;
        let line = tail.get(..stride).ok_or(Error::Data)?;
        raw = tail.get(stride..).ok_or(Error::Data)?;
        current.copy_from_slice(line);
        unfilter(filter, &mut current, &previous, bpp)?;
        let y = y0 + row * dy;
        for i in 0..width {
            let x = x0 + i * dx;
            let pixel = sample(header, &current, i, chunks);
            if let Some(target) = rgba
                .get_mut((y * header.width + x) * 4..)
                .and_then(|t| t.get_mut(..4))
            {
                target.copy_from_slice(&pixel);
            }
        }
        core::mem::swap(&mut previous, &mut current);
    }
    Ok(raw)
}

fn unfilter(filter: u8, row: &mut [u8], previous: &[u8], bpp: usize) -> Result<(), Error> {
    let byte = |row: &[u8], i: Option<usize>| i.and_then(|i| row.get(i)).copied().unwrap_or(0);
    for i in 0..row.len() {
        let left = byte(row, i.checked_sub(bpp));
        let up = byte(previous, Some(i));
        let corner = byte(previous, i.checked_sub(bpp));
        let predictor = match filter {
            0 => 0,
            1 => left,
            2 => up,
            3 => u8::try_from(u16::midpoint(u16::from(left), u16::from(up))).unwrap_or(0),
            4 => paeth(left, up, corner),
            _ => return Err(Error::Data),
        };
        if let Some(value) = row.get_mut(i) {
            *value = value.wrapping_add(predictor);
        }
    }
    Ok(())
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (a16, b16, c16) = (i16::from(a), i16::from(b), i16::from(c));
    let p = a16 + b16 - c16;
    let (pa, pb, pc) = ((p - a16).abs(), (p - b16).abs(), (p - c16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Channel `channel` of pixel `index` on an unfiltered row, at full precision.
fn channel(header: Header, row: &[u8], index: usize, channel: usize) -> u16 {
    let at = index * header.channels() + channel;
    match header.depth {
        16 => u16::from_be_bytes([
            row.get(at * 2).copied().unwrap_or(0),
            row.get(at * 2 + 1).copied().unwrap_or(0),
        ]),
        8 => u16::from(row.get(at).copied().unwrap_or(0)),
        depth => {
            // 1, 2 and 4 bits: one channel (gray or palette), high bits first.
            let bits = usize::from(depth);
            let bit = index * bits;
            let shift = 8 - bits - bit % 8;
            let mask = (1_u16 << bits) - 1;
            (u16::from(row.get(bit / 8).copied().unwrap_or(0)) >> shift) & mask
        }
    }
}

/// One channel as 8 bits: the high byte of 16, and low depths scaled up
/// exactly (2-bit 0b10 becomes 0xAA).
fn eight(depth: u8, value: u16) -> u8 {
    match depth {
        16 => value.to_be_bytes()[0],
        8 => u8::try_from(value).unwrap_or(u8::MAX),
        depth => u8::try_from(value * 255 / ((1 << depth) - 1)).unwrap_or(u8::MAX),
    }
}

fn sample(header: Header, row: &[u8], index: usize, chunks: &Chunks) -> [u8; 4] {
    let get = |c| channel(header, row, index, c);
    let to8 = |v| eight(header.depth, v);
    match header.color {
        3 => chunks
            .palette
            .get(usize::from(get(0)))
            .copied()
            .unwrap_or([0, 0, 0, 255]),
        0 => {
            let v = get(0);
            let g = to8(v);
            [g, g, g, if chunks.key == Some([v; 3]) { 0 } else { 255 }]
        }
        2 => {
            let c = [get(0), get(1), get(2)];
            let alpha = if chunks.key == Some(c) { 0 } else { 255 };
            [to8(c[0]), to8(c[1]), to8(c[2]), alpha]
        }
        4 => {
            let g = to8(get(0));
            [g, g, g, to8(get(1))]
        }
        _ => [to8(get(0)), to8(get(1)), to8(get(2)), to8(get(3))],
    }
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    reason = "Test images are a few pixels wide."
)]
mod tests {
    extern crate std;
    use super::{Error, decode};
    use alloc::{vec, vec::Vec};

    /// A tiny deterministic generator, so failures reproduce.
    fn noise(seed: u32, len: usize) -> Vec<u8> {
        let mut state = seed.wrapping_mul(2_654_435_761).max(1);
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state.to_le_bytes()[1]
            })
            .collect()
    }

    /// The `png` crate's decode, expanded to RGBA8 the way kitty shows it.
    fn reference(data: &[u8]) -> (u32, u32, Vec<u8>) {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().unwrap();
        let mut buffer = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buffer).unwrap();
        let pixels = (info.width * info.height) as usize;
        let mut rgba = Vec::with_capacity(pixels * 4);
        let channels = info.color_type.samples();
        for p in buffer[..pixels * channels].chunks_exact(channels) {
            rgba.extend_from_slice(&match channels {
                1 => [p[0], p[0], p[0], 255],
                2 => [p[0], p[0], p[0], p[1]],
                3 => [p[0], p[1], p[2], 255],
                _ => [p[0], p[1], p[2], p[3]],
            });
        }
        (info.width, info.height, rgba)
    }

    fn encode(
        (width, height): (u32, u32),
        color: png::ColorType,
        depth: png::BitDepth,
        filter: png::Filter,
        extra: impl FnOnce(&mut png::Encoder<'_, &mut Vec<u8>>),
        pixels: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        encoder.set_filter(filter);
        extra(&mut encoder);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(pixels).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn every_colour_type_depth_and_filter_matches_the_png_crate() {
        use png::{BitDepth as D, ColorType as C, Filter as F};
        let cases = [
            (
                C::Grayscale,
                &[D::One, D::Two, D::Four, D::Eight, D::Sixteen][..],
            ),
            (C::Rgb, &[D::Eight, D::Sixteen]),
            (C::Indexed, &[D::One, D::Two, D::Four, D::Eight]),
            (C::GrayscaleAlpha, &[D::Eight, D::Sixteen]),
            (C::Rgba, &[D::Eight, D::Sixteen]),
        ];
        let mut seed = 1;
        for (color, depths) in cases {
            for &depth in depths {
                for filter in [F::NoFilter, F::Sub, F::Up, F::Avg, F::Paeth, F::Adaptive] {
                    // Odd sizes cover partial bytes and short rows.
                    for (width, height) in [(1, 1), (7, 3), (33, 17)] {
                        seed += 1;
                        let bits = color.samples() * depth as usize;
                        let len = (width as usize * bits).div_ceil(8) * height as usize;
                        let pixels = noise(seed, len);
                        let data = encode(
                            (width, height),
                            color,
                            depth,
                            filter,
                            |e| {
                                if color == C::Indexed {
                                    e.set_palette(noise(seed + 7, 768));
                                    e.set_trns(noise(seed + 9, 100));
                                }
                            },
                            &pixels,
                        );
                        let ours = decode(&data, usize::MAX).unwrap();
                        let (w, h, expected) = reference(&data);
                        assert_eq!((ours.width, ours.height), (w, h));
                        assert!(
                            ours.rgba == expected,
                            "{color:?} {depth:?} {filter:?} {width}x{height}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn colour_keys_become_transparent() {
        let gray = encode(
            (4, 1),
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            png::Filter::NoFilter,
            |e| e.set_trns(vec![0, 7]),
            &[7, 8, 7, 9],
        );
        let ours = decode(&gray, usize::MAX).unwrap();
        assert_eq!(
            ours.rgba,
            [7, 7, 7, 0, 8, 8, 8, 255, 7, 7, 7, 0, 9, 9, 9, 255]
        );
        assert_eq!(ours.rgba, reference(&gray).2);
        let rgb = encode(
            (2, 1),
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            png::Filter::NoFilter,
            |e| e.set_trns(vec![0, 1, 0, 2, 0, 3]),
            &[1, 2, 3, 1, 2, 4],
        );
        assert_eq!(
            decode(&rgb, usize::MAX).unwrap().rgba,
            [1, 2, 3, 0, 1, 2, 4, 255]
        );
    }

    /// The `png` crate writes no Adam7, so build one: raw passes, filter 0.
    fn interlaced(width: usize, height: usize, rgba: &[u8]) -> Vec<u8> {
        let mut raw = Vec::new();
        for [x0, y0, dx, dy] in super::ADAM7 {
            for y in (y0..height).step_by(dy) {
                if x0 >= width {
                    continue;
                }
                raw.push(0);
                for x in (x0..width).step_by(dx) {
                    raw.extend_from_slice(&rgba[(y * width + x) * 4..][..4]);
                }
            }
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |kind: &[u8], body: &[u8]| {
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            let crc = crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
        };
        let mut header = Vec::new();
        header.extend_from_slice(&(width as u32).to_be_bytes());
        header.extend_from_slice(&(height as u32).to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 1]);
        chunk(b"IHDR", &header);
        chunk(
            b"IDAT",
            &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6),
        );
        chunk(b"IEND", &[]);
        out
    }
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0_u32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    #[test]
    fn adam7_matches_the_png_crate() {
        for (width, height) in [(1, 1), (3, 2), (9, 9), (17, 5)] {
            let rgba = noise(width as u32 * 31 + height as u32, width * height * 4);
            let data = interlaced(width, height, &rgba);
            let ours = decode(&data, usize::MAX).unwrap();
            assert_eq!(ours.rgba, rgba, "{width}x{height}");
            assert_eq!(reference(&data).2, rgba);
        }
    }

    #[test]
    fn rejects_damage_and_oversize() {
        let good = encode(
            (5, 5),
            png::ColorType::Rgba,
            png::BitDepth::Eight,
            png::Filter::Paeth,
            |_| {},
            &noise(3, 100),
        );
        assert!(decode(&good, usize::MAX).is_ok());
        assert_eq!(
            decode(&good[..good.len() / 2], usize::MAX).unwrap_err(),
            Error::Invalid
        );
        let mut damaged = good.clone();
        let idat = damaged.windows(4).position(|w| w == b"IDAT").unwrap();
        for byte in &mut damaged[idat + 6..idat + 12] {
            *byte ^= 0x5a;
        }
        assert_eq!(decode(&damaged, usize::MAX).unwrap_err(), Error::Data);
        assert_eq!(decode(&good[1..], usize::MAX).unwrap_err(), Error::Invalid);
        assert_eq!(decode(&good, 99).unwrap_err(), Error::TooLarge);
        let mut wide = good.clone();
        wide[16..20].copy_from_slice(&10_001_u32.to_be_bytes());
        assert_eq!(decode(&wide, usize::MAX).unwrap_err(), Error::TooLarge);
        // Every truncation fails cleanly.
        for cut in 0..good.len() {
            let _ = decode(&good[..cut], usize::MAX);
        }
    }
}
