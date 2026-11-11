//! Conversion policy at the API boundary; no low-byte UTF-16 LF counting.

/// Exact LF count over the accepted UTF-16 prefix.
#[must_use]
pub fn wide_line_feeds(text: &[u16], accepted: u32) -> u32 {
    let mut count = 0;
    for &unit in text.iter().take(accepted as usize) {
        if unit == 0x000a {
            count += 1;
        }
    }
    count
}

/// Encoding metadata must be captured at the write, never inferred by the listener.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf16,
    CodePage(u32),
}

/// Select the console output code page for both A writes and console `WriteFile`.
#[must_use]
pub const fn output_encoding(wide: bool, console_output_code_page: u32) -> Encoding {
    if wide {
        Encoding::Utf16
    } else {
        Encoding::CodePage(console_output_code_page)
    }
}

/// Convert UTF-16 into caller-owned UTF-8 scratch without splitting a scalar.
/// Returns source units and destination bytes consumed. Invalid surrogates use U+FFFD.
#[must_use]
pub fn utf16_chunk(source: &[u16], destination: &mut [u8]) -> (usize, usize) {
    let mut units = 0;
    let mut bytes = 0;
    for decoded in char::decode_utf16(source.iter().copied()) {
        let valid = decoded.is_ok();
        let scalar = decoded.unwrap_or(char::REPLACEMENT_CHARACTER);
        let size = scalar.len_utf8();
        if destination.len() - bytes < size {
            break;
        }
        let end = bytes + size;
        let Some(chunk) = destination.get_mut(bytes..end) else {
            break;
        };
        scalar.encode_utf8(chunk);
        units += if valid { scalar.len_utf16() } else { 1 };
        bytes = end;
    }
    (units, bytes)
}

/// Copy UTF-16LE path bytes without splitting a valid surrogate pair. Returns source units consumed.
#[must_use]
pub fn utf16_le_chunk(source: &[u16], destination: &mut [u8]) -> usize {
    let mut units = source.len().min(destination.len() / 2);
    if units < source.len() && units != 0 {
        let previous = source.get(units - 1).copied().unwrap_or(0);
        let next = source.get(units).copied().unwrap_or(0);
        if (0xd800..=0xdbff).contains(&previous) && (0xdc00..=0xdfff).contains(&next) {
            units -= 1;
        }
    }
    for (unit, bytes) in source
        .iter()
        .take(units)
        .zip(destination.chunks_exact_mut(2))
    {
        bytes.copy_from_slice(&unit.to_le_bytes());
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_directory_chunks_are_utf16_without_split_surrogates() {
        let source = [0x43, 0x3a, 0x5c, 0xd83d, 0xde00];
        let mut bytes = [0; 8];
        assert_eq!(utf16_le_chunk(&source, &mut bytes), 3);
        assert_eq!(&bytes[..6], b"C\0:\0\\\0");
        assert_eq!(utf16_le_chunk(&source[3..], &mut bytes), 2);
        assert_eq!(&bytes[..4], &[0x3d, 0xd8, 0x00, 0xde]);
    }
    #[test]
    fn accepted_unicode_prefix_counts_exact_lf() {
        assert_eq!(wide_line_feeds(&[0x010a, 0x020a, 10, 10], 3), 1);
        assert_eq!(wide_line_feeds(&[10], 0), 0);
        assert_eq!(wide_line_feeds(&[10], 8), 1);
    }
    #[test]
    fn scalar_and_surrogate_boundaries() {
        let mut output = [0; 4];
        assert_eq!(utf16_chunk(&[0xd83d, 0xde00, 65], &mut output), (2, 4));
        assert_eq!(&output, "😀".as_bytes());
        assert_eq!(utf16_chunk(&[0xd800, 65], &mut output), (2, 4));
        assert_eq!(&output, "�A".as_bytes());
        assert_eq!(utf16_chunk(&[0xd83d, 0xde00], &mut output[..3]), (0, 0));
    }
    #[test]
    fn code_page_is_explicit_for_both_byte_apis() {
        assert_eq!(output_encoding(false, 932), Encoding::CodePage(932));
        assert_eq!(output_encoding(false, 65001), Encoding::CodePage(65001));
        assert_eq!(output_encoding(true, 437), Encoding::Utf16);
    }
}
