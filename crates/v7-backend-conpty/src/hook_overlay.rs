//! The standalone executable's hook overlay: a zlib-compressed `v7-hook.dll`
//! appended by `cargo xtask package`, followed by a 44-byte trailer:
//! SHA-256 of the inflated DLL, the compressed length (u32 LE) and `V7HOOK02`.
use alloc::vec::Vec;

const MAGIC: &[u8; 8] = b"V7HOOK02";
const TRAILER: usize = 32 + 4 + 8;
/// The hook DLL is about 140 KB; refuse to inflate anything far larger.
const MAX_IMAGE: usize = 4 * 1024 * 1024;

/// The overlay's compressed DLL and the SHA-256 the inflated DLL must have.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Overlay<'a> {
    pub(crate) compressed: &'a [u8],
    pub(crate) hash: &'a [u8],
}

/// `Ok(None)` when the executable carries no overlay (use the sidecar DLL);
/// `Err(87)` when the trailer is present but malformed.
pub(crate) fn find(bytes: &[u8]) -> Result<Option<Overlay<'_>>, u32> {
    let end = bytes.len();
    if end < TRAILER || bytes.get(end - 8..) != Some(MAGIC) {
        return Ok(None);
    }
    let length = u32::from_le_bytes(
        bytes
            .get(end - 12..end - 8)
            .ok_or(87_u32)?
            .try_into()
            .map_err(|_| 87_u32)?,
    ) as usize;
    let payload_end = end - TRAILER;
    let compressed = bytes
        .get(payload_end.checked_sub(length).ok_or(87_u32)?..payload_end)
        .ok_or(87_u32)?;
    let hash = bytes.get(payload_end..end - 12).ok_or(87_u32)?;
    Ok(Some(Overlay { compressed, hash }))
}

/// Inflate the DLL. The caller verifies its SHA-256 against [`Overlay::hash`].
pub(crate) fn inflate(overlay: &Overlay<'_>) -> Result<Vec<u8>, u32> {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(overlay.compressed, MAX_IMAGE)
        .map_err(|_| 13_u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn packaged(dll: &[u8], hash: &[u8; 32]) -> Vec<u8> {
        let compressed = miniz_oxide::deflate::compress_to_vec_zlib(dll, 9);
        let mut exe = b"MZ fake executable".to_vec();
        exe.extend_from_slice(&compressed);
        exe.extend_from_slice(hash);
        exe.extend_from_slice(&u32::try_from(compressed.len()).unwrap().to_le_bytes());
        exe.extend_from_slice(MAGIC);
        exe
    }

    #[test]
    fn round_trips_the_packaged_dll() {
        let dll: Vec<u8> = (0..20_000_u32).map(|i| (i % 251) as u8).collect();
        let exe = packaged(&dll, &[7; 32]);
        let overlay = find(&exe).unwrap().unwrap();
        assert_eq!(overlay.hash, &[7; 32]);
        assert_eq!(inflate(&overlay).unwrap(), dll);
    }

    #[test]
    fn executables_without_an_overlay_use_the_sidecar() {
        assert_eq!(
            find(b"MZ plain executable without any trailer at all......"),
            Ok(None)
        );
        assert_eq!(find(b"short"), Ok(None));
        // The uncompressed format this replaced is not an overlay any more.
        let mut old = vec![0_u8; 100];
        old.extend_from_slice(b"V7HOOK01");
        assert_eq!(find(&old), Ok(None));
    }

    #[test]
    fn rejects_a_length_beyond_the_file_and_corrupt_data() {
        let mut exe = packaged(b"dll bytes", &[1; 32]);
        let at = exe.len() - 12;
        exe[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(find(&exe), Err(87));

        let mut exe = packaged(b"dll bytes dll bytes dll bytes", &[1; 32]);
        exe[20] ^= 0xff;
        let overlay = find(&exe).unwrap().unwrap();
        assert_eq!(inflate(&overlay), Err(13));
    }
}
