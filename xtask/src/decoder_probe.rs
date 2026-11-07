#![no_std]
#![no_main]
extern crate alloc;
use alloc::vec::Vec;
#[cfg(any(feature = "deflate", feature = "xz"))]
const OUTPUT_BYTES_MAX: usize = 32 * 1024 * 1024;
#[cfg(feature = "xz")]
const CHUNK_BYTES: usize = 4096;
v7_platform_windows::entry!(run);
fn run() -> u32 {
    let args = v7_platform_windows::arguments();
    let Some(path) = args.get(1) else {
        return 87;
    };
    let Ok(input) = v7_platform_windows::read_file(path) else {
        return 1;
    };
    match decode(&input) {
        Ok(bytes) => bytes
            .iter()
            .fold(0_u32, |sum, b| sum.wrapping_add(u32::from(*b))),
        Err(()) => 1,
    }
}
#[cfg(all(feature = "deflate", not(feature = "xz")))]
fn decode(bytes: &[u8]) -> Result<Vec<u8>, ()> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, OUTPUT_BYTES_MAX).map_err(|_| ())
}
#[cfg(feature = "xz")]
fn decode(bytes: &[u8]) -> Result<Vec<u8>, ()> {
    use lzma_rust2::Read;
    let mut reader = lzma_rust2::XzReader::new(bytes, false);
    let mut output = Vec::new();
    let mut buffer = [0; CHUNK_BYTES];
    for _ in 0..=OUTPUT_BYTES_MAX / CHUNK_BYTES {
        let count = reader.read(&mut buffer).map_err(|_| ())?;
        if count == 0 {
            return Ok(output);
        }
        if output.len() + count > OUTPUT_BYTES_MAX {
            return Err(());
        }
        output.extend_from_slice(buffer.get(..count).ok_or(())?);
    }
    Err(())
}
#[cfg(not(any(feature = "deflate", feature = "xz")))]
fn decode(bytes: &[u8]) -> Result<Vec<u8>, ()> {
    Ok(Vec::from(bytes))
}
